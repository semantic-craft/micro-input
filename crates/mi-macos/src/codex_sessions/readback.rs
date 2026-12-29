use super::{
    is_valid_uuid, workspace_matches_toolbar_project, CodexCoreDbs, CodexDbs,
    CodexThreadFingerprint, CodexWindowSnapshot,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MAX_SNIPPETS: usize = 8;
const MAX_SNIPPET_CHARS: usize = 80;
const MIN_SUBSTRING_SNIPPET_CHARS: usize = 12;
const MAX_RESOLVE_CANDIDATES: usize = 24;
pub(super) const MAX_ITEM_JSON_BYTES: usize = 262_144;
pub(super) const MAX_THREAD_CORPUS_BYTES: usize = 65_536;
pub(super) const MAX_THREAD_SNIPPETS: usize = 512;

pub(super) struct ThreadTextIndex {
    pub(super) snippets: Vec<String>,
    pub(super) corpus: String,
}

impl CodexDbs {
    pub(super) fn thread_snippets(
        &self,
        thread_id: &str,
        max_items: usize,
    ) -> Result<ThreadTextIndex, String> {
        let mut stmt = self.history.db.prepare(
            "SELECT item_json FROM thread_items WHERE thread_id = ?1 AND item_type IN ('agentMessage', 'userMessage') ORDER BY rollout_ordinal DESC LIMIT ?2",
        )?;
        stmt.bind_text(1, thread_id)?;
        stmt.bind_int64(2, max_items as i64)?;
        let mut snippets = Vec::new();
        let mut seen = BTreeSet::new();
        let mut corpus = String::new();
        while stmt.step()? {
            if corpus.len() >= MAX_THREAD_CORPUS_BYTES && snippets.len() >= MAX_THREAD_SNIPPETS {
                break;
            }
            let Some(raw_json) = stmt.col_bounded_text(0, MAX_ITEM_JSON_BYTES)? else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<Value>(&raw_json) else {
                continue;
            };
            let lines = extract_normalized_lines_from_value(&parsed);
            if corpus.len() < MAX_THREAD_CORPUS_BYTES {
                for line in &lines {
                    if !push_bounded_corpus(&mut corpus, line, MAX_THREAD_CORPUS_BYTES) {
                        break;
                    }
                }
            }
            if snippets.len() < MAX_THREAD_SNIPPETS {
                for line in &lines {
                    if let Some(snippet) = line_to_snippet(line) {
                        if seen.insert(snippet.clone()) {
                            snippets.push(snippet);
                            if snippets.len() >= MAX_THREAD_SNIPPETS {
                                break;
                            }
                        }
                    }
                }
            }
        }
        Ok(ThreadTextIndex { snippets, corpus })
    }
}

fn push_bounded_corpus(corpus: &mut String, addition: &str, max_bytes: usize) -> bool {
    if corpus.len() >= max_bytes {
        return false;
    }
    if addition.is_empty() {
        return true;
    }
    if !corpus.is_empty() {
        if corpus.len() + 1 >= max_bytes {
            return false;
        }
        corpus.push('\n');
    }
    let remaining = max_bytes - corpus.len();
    if addition.len() <= remaining {
        corpus.push_str(addition);
        corpus.len() < max_bytes
    } else {
        let mut end = remaining.min(addition.len());
        while end > 0 && !addition.is_char_boundary(end) {
            end -= 1;
        }
        corpus.push_str(&addition[..end]);
        false
    }
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_inline_markdown(raw: &str) -> String {
    let mut s = raw.trim_start();
    loop {
        if let Some(rest) = ["- ", "* ", "+ ", "> "]
            .iter()
            .find_map(|p| s.strip_prefix(p))
        {
            s = rest.trim_start();
        } else if let Some(rest) = Some(s.trim_start_matches('#'))
            .filter(|r| r.len() < s.len() && (r.is_empty() || r.starts_with(char::is_whitespace)))
        {
            s = rest.trim_start();
        } else {
            if s == ">" {
                s = "";
            }
            break;
        }
    }

    let mut unlinked = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        unlinked.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some((label, after_close)) = after_open
            .find(']')
            .map(|close| (&after_open[..close], &after_open[close + 1..]))
            .filter(|(label, after)| !label.contains('[') && after.starts_with('('))
        {
            if let Some(close_paren) = after_close[1..].find(')') {
                unlinked.push_str(label);
                rest = &after_close[1 + close_paren + 1..];
                continue;
            }
        }
        unlinked.push('[');
        rest = after_open;
    }
    unlinked.push_str(rest);

    let cleaned = unlinked.replace(['`', '*'], "");
    collapse_whitespace(cleaned.trim_end().trim_end_matches('\\'))
}

fn extract_normalized_lines_from_value(parsed: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    let texts = parsed
        .get("text")
        .into_iter()
        .chain(
            parsed
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|part| part.get("text")),
        )
        .filter_map(Value::as_str);
    for raw in texts {
        for line in raw.lines() {
            let trimmed_raw = line.trim();
            if trimmed_raw.starts_with("```")
                || (trimmed_raw.starts_with('<') && trimmed_raw.ends_with('>'))
                || trimmed_raw.starts_with("[{\"")
                || trimmed_raw.starts_with("{\"")
            {
                continue;
            }
            let normalized = strip_inline_markdown(trimmed_raw);
            if !normalized.is_empty() {
                lines.push(normalized);
            }
        }
    }
    lines
}

fn line_to_snippet(normalized: &str) -> Option<String> {
    let snippet = normalized
        .chars()
        .take(MAX_SNIPPET_CHARS)
        .collect::<String>()
        .trim_end()
        .to_owned();
    (snippet.chars().count() >= 2 && snippet.chars().any(char::is_alphanumeric)).then_some(snippet)
}

fn snippet_overlaps_peer(snippet: &str, peer_set: &BTreeSet<&str>, peer_corpus: &str) -> bool {
    peer_set.contains(snippet)
        || (snippet.chars().count() >= MIN_SUBSTRING_SNIPPET_CHARS && peer_corpus.contains(snippet))
}

pub fn read_codex_thread_fingerprint(
    codex_home: &Path,
    thread_id: &str,
    host_id: &str,
) -> Result<CodexThreadFingerprint, String> {
    if !is_valid_uuid(thread_id) {
        return Err(format!("blocked:invalid_codex_thread_id:{thread_id}"));
    }
    if host_id.trim().is_empty() {
        return Err("blocked:empty_codex_host_id".into());
    }
    let dbs = CodexDbs::open(codex_home)?;
    dbs.thread_fingerprint(thread_id, host_id)
}

impl CodexDbs {
    fn thread_fingerprint(
        &self,
        thread_id: &str,
        host_id: &str,
    ) -> Result<CodexThreadFingerprint, String> {
        if !is_valid_uuid(thread_id) {
            return Err(format!("blocked:invalid_codex_thread_id:{thread_id}"));
        }
        if host_id.trim().is_empty() {
            return Err("blocked:empty_codex_host_id".into());
        }

        let mut target_stmt = self.core.codex.prepare(
            "SELECT c.display_title, COALESCE(c.cwd, '') \
         FROM local_thread_catalog c \
         LEFT JOIN local_thread_catalog_hosts h ON c.host_id = h.host_id \
         WHERE c.thread_id = ?1 \
           AND c.host_id = ?2 \
           AND c.missing_candidate = 0 \
           AND COALESCE(h.host_kind, '') != 'chatgpt' \
           AND COALESCE(c.source_kind, '') != 'chatgpt' \
         LIMIT 1",
        )?;
        target_stmt.bind_text(1, thread_id)?;
        target_stmt.bind_text(2, host_id)?;
        if !target_stmt.step()? {
            return Err(format!(
                "blocked:codex_thread_missing:{host_id}:{thread_id}"
            ));
        }
        if self.is_thread_archived(thread_id)? {
            return Err(format!(
                "blocked:codex_thread_archived:{host_id}:{thread_id}"
            ));
        }
        let display_title = target_stmt.col_text(0)?;
        let cwd = target_stmt.col_text(1)?;
        let project_name = (!cwd.trim().is_empty())
            .then(|| Path::new(&cwd).file_name().and_then(|s| s.to_str()))
            .flatten()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let target_index = self.thread_snippets(thread_id, 256)?;
        let mut sibling_stmt = self.core.codex.prepare(
            "SELECT c.thread_id \
         FROM local_thread_catalog c \
         LEFT JOIN local_thread_catalog_hosts h ON c.host_id = h.host_id \
         WHERE c.display_title = ?1 \
           AND c.missing_candidate = 0 \
           AND COALESCE(h.host_kind, '') != 'chatgpt' \
           AND COALESCE(c.source_kind, '') != 'chatgpt' \
           AND NOT (c.thread_id = ?2 AND c.host_id = ?3) \
         ORDER BY COALESCE(c.source_updated_at, c.source_recency_at, 0) DESC LIMIT 24",
        )?;
        sibling_stmt.bind_text(1, &display_title)?;
        sibling_stmt.bind_text(2, thread_id)?;
        sibling_stmt.bind_text(3, host_id)?;

        let mut sibling_candidates = Vec::new();
        let mut sibling_corpus = String::new();
        let max_sibling_corpus_bytes = MAX_THREAD_CORPUS_BYTES * 4;
        while sibling_stmt.step()? {
            let sib_id = sibling_stmt.col_text(0)?;
            if !is_valid_uuid(&sib_id) || self.is_thread_archived(&sib_id)? {
                continue;
            }
            let sib_index = self.thread_snippets(&sib_id, 256)?;
            sibling_candidates.extend(sib_index.snippets);
            if sibling_corpus.len() < max_sibling_corpus_bytes && !sib_index.corpus.is_empty() {
                let _ = push_bounded_corpus(
                    &mut sibling_corpus,
                    &sib_index.corpus,
                    max_sibling_corpus_bytes,
                );
            }
        }

        let target_set: BTreeSet<&str> = target_index.snippets.iter().map(String::as_str).collect();
        let sibling_set: BTreeSet<&str> = sibling_candidates.iter().map(String::as_str).collect();

        let (long_unique, short_unique): (Vec<String>, Vec<String>) = target_index
            .snippets
            .iter()
            .filter(|s| {
                !snippet_overlaps_peer(s.as_str(), &sibling_set, &sibling_corpus)
                    && s.chars().count() >= 2
            })
            .cloned()
            .partition(|s| s.chars().count() >= MIN_SUBSTRING_SNIPPET_CHARS);
        let target_snippets: Vec<String> = long_unique
            .into_iter()
            .chain(short_unique)
            .take(MAX_SNIPPETS)
            .collect();

        let mut seen_siblings = BTreeSet::new();
        let conflicting_sibling_snippets: Vec<String> = sibling_candidates
            .into_iter()
            .filter(|snippet| {
                !snippet_overlaps_peer(snippet.as_str(), &target_set, &target_index.corpus)
                    && snippet.chars().count() >= 2
                    && seen_siblings.insert(snippet.clone())
            })
            .collect();

        Ok(CodexThreadFingerprint {
            thread_id: thread_id.to_owned(),
            host_id: host_id.to_owned(),
            display_title,
            project_name,
            target_snippets,
            conflicting_sibling_snippets,
        })
    }
}
fn percent_encode_query_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode_query_value(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn extract_codex_thread_from_url(url: &str) -> Option<(String, Option<String>)> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_frag = trimmed.split('#').next()?;
    let (path_part, query_part) = match without_frag.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (without_frag, None),
    };

    let after_threads = if let Some((scheme, rest)) = path_part.split_once("://") {
        if scheme.eq_ignore_ascii_case("codex") {
            rest.strip_prefix("threads/")?
        } else {
            rest.rsplit_once("/threads/")?.1
        }
    } else if let Some(rest) = path_part.strip_prefix("/threads/") {
        rest
    } else if let Some(rest) = path_part.strip_prefix("threads/") {
        rest
    } else {
        path_part.rsplit_once("/threads/")?.1
    };

    let raw_tid = after_threads.split('/').next()?;
    if !is_valid_uuid(raw_tid) {
        return None;
    }
    let trailing = after_threads.strip_prefix(raw_tid)?;
    if !trailing.is_empty() && trailing != "/" {
        return None;
    }

    let mut host_id: Option<String> = None;
    if let Some(query) = query_part {
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = match pair.split_once('=') {
                Some((k, v)) => (k, Some(v)),
                None => (pair, None),
            };
            if key != "hostId" {
                continue;
            }
            if host_id.is_some() {
                return None;
            }
            let raw_value = value?;
            if raw_value.is_empty() {
                return None;
            }
            let decoded = percent_decode_query_value(raw_value)?;
            if decoded.is_empty()
                || decoded.trim() != decoded
                || decoded.chars().any(char::is_control)
            {
                return None;
            }
            host_id = Some(decoded);
        }
    }

    Some((raw_tid.to_ascii_lowercase(), host_id))
}

pub fn build_codex_thread_deeplink(thread_id: &str, host_id: &str) -> Result<String, String> {
    if !is_valid_uuid(thread_id) {
        return Err(format!("blocked:invalid_codex_thread_id:{thread_id}"));
    }
    let host_id = host_id.trim();
    if host_id.is_empty() {
        return Err("blocked:empty_codex_host_id".into());
    }
    if host_id == "local" {
        Ok(format!("codex://threads/{thread_id}"))
    } else {
        Ok(format!(
            "codex://threads/{thread_id}?hostId={}",
            percent_encode_query_value(host_id)
        ))
    }
}

struct SnapshotTextIndex<'a> {
    trimmed_nodes: BTreeSet<&'a str>,
    searchable: Vec<String>,
}

impl<'a> SnapshotTextIndex<'a> {
    fn new(snap: &'a CodexWindowSnapshot) -> Self {
        let all = snap
            .main_pane_texts
            .iter()
            .chain(&snap.active_sidebar_texts);
        let trimmed_nodes = all.clone().map(|t| t.trim()).collect();
        let mut searchable: Vec<String> = all.map(|t| collapse_whitespace(t)).collect();
        searchable.push(collapse_whitespace(&snap.main_pane_texts.join(" ")));
        searchable.push(collapse_whitespace(&snap.active_sidebar_texts.join(" ")));
        Self {
            trimmed_nodes,
            searchable,
        }
    }
}

fn snippet_matches_snapshot(snippet: &str, snap_ctx: &SnapshotTextIndex<'_>) -> bool {
    let trimmed = snippet.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().count() < MIN_SUBSTRING_SNIPPET_CHARS {
        return snap_ctx.trimmed_nodes.contains(trimmed);
    }
    let collapsed = collapse_whitespace(trimmed);
    snap_ctx.searchable.iter().any(|t| t.contains(&collapsed))
}

fn verify_codex_window_readback_inner(
    fp: &CodexThreadFingerprint,
    snap: &CodexWindowSnapshot,
    allow_sidebar_title_fallback: bool,
) -> Result<(), String> {
    if snap.has_resume_error {
        return Err("unconfirmed:codex_resume_error".into());
    }
    let expected_title = fp.display_title.trim();
    if !expected_title.is_empty() {
        let title_matches_window = snap.window_title.trim() == expected_title;
        let title_matches_sidebar = allow_sidebar_title_fallback
            && snap
                .active_sidebar_texts
                .iter()
                .any(|text| text.trim() == expected_title);
        if !title_matches_window && !title_matches_sidebar {
            return Err("unconfirmed:codex_title_mismatch".into());
        }
    }
    if let Some(expected_project) = fp
        .project_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !snap
            .toolbar_project
            .as_deref()
            .is_some_and(|actual| actual.trim().eq_ignore_ascii_case(expected_project))
        {
            return Err("unconfirmed:codex_project_mismatch".into());
        }
    }
    let snap_ctx = SnapshotTextIndex::new(snap);
    if fp
        .conflicting_sibling_snippets
        .iter()
        .any(|bad| snippet_matches_snapshot(bad, &snap_ctx))
    {
        return Err("unconfirmed:codex_conflicting_sibling_detected".into());
    }
    if !fp.target_snippets.is_empty()
        && !fp
            .target_snippets
            .iter()
            .any(|snippet| snippet_matches_snapshot(snippet, &snap_ctx))
    {
        return Err("unconfirmed:codex_target_snippet_missing".into());
    }
    Ok(())
}

pub fn verify_codex_window_readback(
    fp: &CodexThreadFingerprint,
    snap: &CodexWindowSnapshot,
) -> Result<(), String> {
    verify_codex_window_readback_inner(fp, snap, false)
}

fn resolve_host_id_for_url_thread(codex_home: &Path, thread_id: &str) -> Result<String, String> {
    let core = match CodexCoreDbs::open(codex_home) {
        Ok(core) => core,
        Err(err)
            if err.starts_with("blocked:codex_home_missing:")
                || err.starts_with("blocked:codex_sqlite_missing:") =>
        {
            return Ok("local".to_owned());
        }
        Err(err) => return Err(err),
    };
    if core.is_thread_archived(thread_id)? {
        return Err("blocked:no_active_conversation".into());
    }
    let mut stmt = core.codex.prepare(
        "SELECT c.host_id, c.missing_candidate, \
                COALESCE(h.host_kind, ''), COALESCE(c.source_kind, '') \
         FROM local_thread_catalog c \
         LEFT JOIN local_thread_catalog_hosts h ON c.host_id = h.host_id \
         WHERE c.thread_id = ?1",
    )?;
    stmt.bind_text(1, thread_id)?;
    let mut valid_hosts = BTreeSet::new();
    let mut saw_chatgpt = false;
    while stmt.step()? {
        let host_id = stmt.col_text(0)?;
        let missing_candidate = stmt.col_int64(1) != 0;
        let host_kind = stmt.col_text(2)?;
        let source_kind = stmt.col_text(3)?;
        if host_kind == "chatgpt" || source_kind == "chatgpt" {
            saw_chatgpt = true;
            continue;
        }
        if !missing_candidate && !host_id.trim().is_empty() {
            valid_hosts.insert(host_id.trim().to_owned());
        }
    }
    match valid_hosts.len() {
        0 => {
            if saw_chatgpt {
                Err("blocked:no_active_conversation".into())
            } else {
                Ok("local".to_owned())
            }
        }
        1 => Ok(valid_hosts.into_iter().next().unwrap()),
        _ => Err("blocked:codex_thread_ambiguous".into()),
    }
}

pub fn resolve_active_codex_thread_deeplink(
    codex_home: &Path,
    snap: &CodexWindowSnapshot,
) -> Result<String, String> {
    if snap.has_resume_error {
        return Err("blocked:codex_resume_error".into());
    }

    // Fast path: inspect AXWebArea AXURL values first.
    let mut url_threads: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for raw_url in &snap.web_area_urls {
        if let Some((thread_id, host_id_opt)) = extract_codex_thread_from_url(raw_url) {
            let entry = url_threads.entry(thread_id).or_default();
            if let Some(host_id) = host_id_opt {
                entry.insert(host_id);
            }
        }
    }
    if url_threads.len() > 1 {
        return Err("blocked:codex_thread_ambiguous".into());
    }
    if let Some((thread_id, host_ids)) = url_threads.into_iter().next() {
        if host_ids.len() > 1 {
            return Err("blocked:codex_thread_ambiguous".into());
        }
        let host_id = if let Some(host_id) = host_ids.into_iter().next() {
            host_id
        } else {
            resolve_host_id_for_url_thread(codex_home, &thread_id)?
        };
        return build_codex_thread_deeplink(&thread_id, &host_id);
    }

    // Fallback path: AX snapshot + read-only SQLite + fingerprint disambiguation.
    let window_title = snap.window_title.trim();
    let has_active_sidebar = snap
        .active_sidebar_texts
        .iter()
        .any(|text| !text.trim().is_empty());
    let has_main_pane = snap
        .main_pane_texts
        .iter()
        .any(|text| !text.trim().is_empty());
    if !has_active_sidebar && !has_main_pane {
        return Err("blocked:no_active_conversation".into());
    }
    if window_title == "ChatGPT" && (!has_active_sidebar || !has_main_pane) {
        return Err("blocked:no_active_conversation".into());
    }
    let use_sidebar_title = window_title.is_empty() || window_title == "Codex";
    if use_sidebar_title && !has_active_sidebar {
        return Err("blocked:no_active_conversation".into());
    }

    let core = CodexCoreDbs::open(codex_home)?;
    let (child_thread_ids, _) = super::load_parent_hierarchy(&core.state)?;

    let mut target_titles: Vec<&str> = Vec::new();
    if use_sidebar_title {
        for raw in &snap.active_sidebar_texts {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !target_titles.contains(&trimmed) {
                target_titles.push(trimmed);
                if target_titles.len() >= 32 {
                    break;
                }
            }
        }
    } else {
        target_titles.push(window_title);
    }

    let mut stmt = core.codex.prepare(
        "SELECT c.thread_id, c.host_id, c.display_title, COALESCE(c.cwd, ''), \
                COALESCE(c.source_updated_at, c.source_recency_at, 0) \
         FROM local_thread_catalog c \
         LEFT JOIN local_thread_catalog_hosts h ON c.host_id = h.host_id \
         WHERE c.missing_candidate = 0 \
           AND COALESCE(h.host_kind, '') != 'chatgpt' \
           AND COALESCE(c.source_kind, '') != 'chatgpt' \
           AND TRIM(c.display_title) = ?1 \
         ORDER BY COALESCE(c.source_updated_at, c.source_recency_at, 0) DESC \
         LIMIT 64",
    )?;

    let mut seen_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    let mut ranked_candidates: Vec<(f64, String, String)> = Vec::new();
    for target_title in target_titles {
        stmt.reset()?;
        stmt.bind_text(1, target_title)?;
        while stmt.step()? {
            let thread_id = stmt.col_text(0)?;
            let host_id = stmt.col_text(1)?;
            let cwd = stmt.col_text(3)?;
            let recency = stmt.col_double(4);
            let host_trimmed = host_id.trim();
            if !is_valid_uuid(&thread_id)
                || host_trimmed.is_empty()
                || child_thread_ids.contains(&thread_id)
                || !workspace_matches_toolbar_project(&cwd, snap.toolbar_project.as_deref())
            {
                continue;
            }
            if core.is_thread_archived(&thread_id)? {
                continue;
            }
            let key = (thread_id.clone(), host_trimmed.to_owned());
            if seen_pairs.insert(key) {
                ranked_candidates.push((recency, thread_id, host_trimmed.to_owned()));
            }
        }
    }
    drop(stmt);

    ranked_candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked_candidates.truncate(MAX_RESOLVE_CANDIDATES);

    if ranked_candidates.is_empty() {
        return Err("blocked:no_active_conversation".into());
    }

    let dbs = CodexDbs::from_core(codex_home, core)?;
    let mut verified: Vec<(String, String)> = Vec::new();
    for (_, thread_id, host_id) in ranked_candidates {
        let Ok(fp) = dbs.thread_fingerprint(&thread_id, &host_id) else {
            continue;
        };
        if verify_codex_window_readback_inner(&fp, snap, use_sidebar_title).is_ok() {
            verified.push((thread_id, host_id));
            if verified.len() >= 2 {
                return Err("blocked:codex_thread_ambiguous".into());
            }
        }
    }

    match verified.as_slice() {
        [(thread_id, host_id)] => build_codex_thread_deeplink(thread_id, host_id),
        [] => Err("blocked:no_active_conversation".into()),
        _ => Err("blocked:codex_thread_ambiguous".into()),
    }
}
