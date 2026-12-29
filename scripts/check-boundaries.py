import hashlib
from collections.abc import Iterable
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parent.parent

_CLEAN_ROOM_COMMON_RULES: tuple[tuple[str, re.Pattern[str]], ...] = (
    ('.scratch/native-redesign', re.compile(r'\.scratch/native-redesign', re.IGNORECASE)),
    ('.scratch/firmware-check', re.compile(r'\.scratch/firmware-check', re.IGNORECASE)),
    ('.scratch/input-study', re.compile(r'\.scratch/input-study(?:/|\b)', re.IGNORECASE)),
    ('~/agent-tasks', re.compile(r'~/agent-tasks', re.IGNORECASE)),
    ('/Applications/input.app', re.compile(r'/Applications/input\.app', re.IGNORECASE)),
    ('vendor bundle/asar path', re.compile(r'app\.asar|dist-electron', re.IGNORECASE)),
    ('vendor hashed chunk', re.compile(r'\b(?:device_config_data|Main|smart_action|PermissionsGuide)-[A-Za-z0-9_-]{6,}\b')),
    ('REA evidence ID', re.compile(r'\bev_[0-9a-f]{16,}\b', re.IGNORECASE)),
    ('vendor bundle offset', re.compile(r'\b[MKPRUW]:\d')),
    ('firmware disassembly address', re.compile(r'\b0x(?:420[0-9a-fA-F]{5}|3c1[0-9a-fA-F]{5}|012598|012f24)\b', re.IGNORECASE)),
    ('firmware internal source file', re.compile(r'\b(?:wl_[A-Za-z0-9_]+|api_lighting)\.cpp\b', re.IGNORECASE)),
    ('host build CL number', re.compile(r'\bCL[: ]+\d{6,}\b')),
    ('non-synthetic serial port', re.compile(r'/dev/cu\.usbmodem\d+', re.IGNORECASE)),
    ('device flash backup id', re.compile(r'firmware-\d{12,}', re.IGNORECASE)),
    ('internal triage path', re.compile(r'input-app-lean-triage', re.IGNORECASE)),
    ('personal notary profile', re.compile(r'\bxw-notary\b', re.IGNORECASE)),
    (
        'custom notary profile',
        re.compile(
            r'(?<![\\a-z0-9])(?!xw-notary(?![a-z0-9-])|macos-notary(?![a-z0-9-]))[a-z0-9][a-z0-9-]*-notary(?![a-z0-9-])',
            re.IGNORECASE,
        ),
    ),
)
_MAC_RE = re.compile(r'(?<![0-9A-Za-z])(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}(?![0-9A-Za-z])')
_MAC_OCTET_BEFORE_RE = re.compile(r'(?:^|[^0-9A-Za-z])[0-9A-Fa-f]{2}[:-]$')
_MAC_OCTET_AFTER_RE = re.compile(r'^[:-][0-9A-Fa-f]{2}(?:$|[^0-9A-Za-z])')
_ALLOWED_SYNTHETIC_MACS = frozenset({
    '000000000000',
    'aabbccddeeff',
    'aabbcc112233',
    '112233445566',
    '02005e100001',
    'ffffffffffff',
})
_CLEAN_ROOM_HASH_SALT = b'mi-cleanroom-v1:'
_HEX40_RE = re.compile(r'(?<![0-9a-fA-F])(?:0[xX])?([0-9a-fA-F]{40})(?![0-9a-fA-F])')
_HEX64_RE = re.compile(r'(?<![0-9a-fA-F])(?:0[xX])?([0-9a-fA-F]{64})(?![0-9a-fA-F])')
_BANNED_SHA1_TOKEN_DIGESTS = frozenset({
    'fc58f7710e256fbdf9e20f619221de2cbb994de53a058c3ea96043f0b2f1db15',
})
_BANNED_SHA256_PREFIX16_DIGESTS = frozenset({
    '19e5a8098322a291fcdd5c83c7ae400718f500ded4fcc808428eb512e4151005',
    '81e4924894f8c342c58d363668162dfe70572133f91fc450249eec9016c4adc4',
    '9da100e9e39093fca628833528d9c20982fcfee4dd0f0f5811bdf2b72ea20fc4',
    '396b1fcad768472583ad4dc0524572899bae3d38bb0da0deb8ef50f0877998d7',
    '56da296e6c83fbdccce3be9c5019c23c43190f812177157484532ef0d05b31ea',
    '599637330c68e98a1552fbe0b67da97428374ffdd7c844ad3a9dbbe45561d121',
    '35b6e3fee45a34959d5bb03a3384a27b9b9d403c40f751a57779e28aa85abb58',
    '38b93dcbd6914198257013b674a03b8d7fa02376327acfe50ecf064187d287cb',
    '8ab2139f428ae9ce69a79a6e1faab80843b715bf5442142386a9cabaffa2c712',
})
_MD_TIMESTAMPED_QA_RUN = re.compile(r'\.scratch/qa-runs/\d{10,}', re.IGNORECASE)
_HOME_PATH_RE = re.compile(r'/Users/(?!(?:example|test|private|Shared)(?:/|["\'\s),]|$))[A-Za-z0-9._-]+')
_CHAR_ESCAPE_RE = re.compile(r"\\(?:['\"\\nrt0]|x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,24}\})'")
_UNIX_CONNECT_RE = re.compile(r'\bUnixStream\s*::\s*connect\s*\(')
_EXTERN_FN_RE = re.compile(r'\bextern(?:\s+(?=[A-Za-z_])|\s+)fn\s+([A-Za-z0-9_]+)\s*(?:<|\()')
_FFI_GUARD_CALL_RE = re.compile(r'\bffi_guard\s*\(')
_TCP_LISTENER_BIND_RE = re.compile(r'\bTcpListener\s*::\s*bind\b')
_LSAPPINFO_SPAWN_RE = re.compile(r'\bCommand\s*::\s*new\s*\(\s*"[^"]*lsappinfo"')
_ACTIVE_CHAT_TURNS_ROWID_RE = re.compile(
    r'active_chat_turns[^;]{0,240}\browid\b|\browid\b[^;]{0,240}active_chat_turns',
    re.IGNORECASE | re.DOTALL,
)
_SWIFTUI_RE = re.compile(
    r'import\s+(?:(?:typealias|struct|class|enum|protocol|let|var|func)\s+)?`?SwiftUI'
    r'|NSHostingView|NSHostingController|NSViewRepresentable'
)
_SUBSECOND_REPEATING_TIMER_RE = re.compile(
    r'\bTimer\s*(?:\(\s*timeInterval\s*:|\.scheduledTimer\s*\(\s*withTimeInterval\s*:)\s*'
    r'(0?\.\d+)\s*,[^)\n]{0,120}\brepeats\s*:\s*true\b'
)
_ACCESSIBILITY_ID_CALL_RE = re.compile(
    r'\.(?:setAccessibilityIdentifier|accessibilityIdentifier)\s*\('
    r'|\.accessibility\s*\(\s*identifier\s*:'
)
_ACCESSIBILITY_ID_REF_RE = re.compile(r'\bAccessibilityID\s*\.')
_ACCESSIBILITY_REGISTRY_REL_PATH = 'app/MicroInput/Sources/MicroInputUI/AccessibilityRegistry.swift'
_EXPECTED_FFI_EXPORTS = frozenset({
    'mi_core_run_qa_from_env',
    'mi_core_acquire_instance_lock',
    'mi_core_release_instance_lock',
    'mi_core_new',
    'mi_core_free',
    'mi_core_project_json',
    'mi_core_dispatch_json',
    'mi_core_poll_json',
    'mi_core_set_wake_callback',
    'mi_core_next_poll_interval_ms',
    'mi_core_string_free',
})
_FORBIDDEN_TRANSPORT_DEPS = frozenset({'mi-model', 'mi-proto', 'mi-macos'})
_FORBIDDEN_APP_CAPABILITY_TOKENS: tuple[str, ...] = (
    'CoreBluetooth',
    'NSBluetoothAlwaysUsageDescription',
    'SMJobBless',
    'espflash',
    'serialport',
    'IOSerial',
)


def _is_ident_char(ch: str) -> bool:
    return ch.isalnum() or ch == '_'


def _advance_quoted_string(src: str, quote_idx: int) -> int:
    n = len(src)
    j = quote_idx + 1
    while j < n:
        if src[j] == '\\':
            j += 2
        elif src[j] == '"':
            return j + 1
        else:
            j += 1
    return n


def _advance_char_literal_from_quote(src: str, quote_idx: int) -> int | None:
    n = len(src)
    if quote_idx + 2 < n and src[quote_idx + 1] == '\\':
        m = _CHAR_ESCAPE_RE.match(src, quote_idx + 1)
        if m:
            return m.end()
    elif (
        quote_idx + 2 < n
        and src[quote_idx + 1] not in ('\\', "'", '\n', '\r')
        and src[quote_idx + 2] == "'"
    ):
        return quote_idx + 3
    return None


def _advance_block_comment(src: str, idx: int) -> int:
    n = len(src)
    depth = 1
    j = idx + 2
    while j < n and depth > 0:
        if src.startswith('/*', j):
            depth += 1
            j += 2
        elif src.startswith('*/', j):
            depth -= 1
            j += 2
        else:
            j += 1
    return j


def _advance_rust_trivia_or_literal(src: str, idx: int) -> int | None:
    n = len(src)
    ch = src[idx]
    if ch in ' \t\r\n':
        return idx + 1
    if src.startswith('//', idx):
        end = src.find('\n', idx + 2)
        return n if end == -1 else end + 1
    if src.startswith('/*', idx):
        return _advance_block_comment(src, idx)
    at_ident_boundary = idx == 0 or not _is_ident_char(src[idx - 1])
    if at_ident_boundary:
        raw_prefix_len = 2 if src[idx : idx + 2] in ('br', 'rb', 'cr', 'rc') else (1 if ch == 'r' else 0)
        if raw_prefix_len:
            j = idx + raw_prefix_len
            while j < n and src[j] == '#':
                j += 1
            if j < n and src[j] == '"':
                closing = '"' + '#' * (j - idx - raw_prefix_len)
                end = src.find(closing, j + 1)
                return n if end == -1 else end + len(closing)
        if ch in ('b', 'c') and idx + 1 < n and src[idx + 1] == '"':
            return _advance_quoted_string(src, idx + 1)
        if ch == 'b' and idx + 1 < n and src[idx + 1] == "'":
            return _advance_char_literal_from_quote(src, idx + 1)
    if ch == '"':
        return _advance_quoted_string(src, idx)
    if ch == "'":
        return _advance_char_literal_from_quote(src, idx)
    return None


def _blank_rust_comments_and_literals(src: str) -> str:
    n = len(src)
    out: list[str] = []
    i = 0
    while i < n:
        if src[i] in ' \t\r\n':
            out.append(src[i])
            i += 1
            continue
        skipped = _advance_rust_trivia_or_literal(src, i)
        if skipped is not None:
            out.append(re.sub(r'[^\n]', ' ', src[i:skipped]))
            i = skipped
            continue
        out.append(src[i])
        i += 1
    return ''.join(out)


def _swift_string_open(src: str, idx: int) -> tuple[int, int, bool] | None:
    n = len(src)
    j = idx
    while j < n and src[j] == '#':
        j += 1
    hashes = j - idx
    if j >= n or src[j] != '"':
        return None
    if src.startswith('"""', j):
        return (j + 3, hashes, True)
    return (j + 1, hashes, False)


def _scan_swift_string(
    src: str,
    open_start: int,
    content_start: int,
    hashes: int,
    is_multiline: bool,
    blank_strings: bool,
) -> tuple[list[str], int]:
    n = len(src)
    out: list[str] = []
    open_tok = src[open_start:content_start]
    out.append(re.sub(r'[^\n]', ' ', open_tok) if blank_strings else open_tok)
    i = content_start
    close_tok = ('"""' if is_multiline else '"') + ('#' * hashes)
    escape_prefix = '\\' + ('#' * hashes)
    interp_prefix = escape_prefix + '('
    while i < n:
        if src.startswith(close_tok, i):
            out.append(re.sub(r'[^\n]', ' ', close_tok) if blank_strings else close_tok)
            return out, i + len(close_tok)
        if src.startswith(interp_prefix, i):
            out.append(re.sub(r'[^\n]', ' ', interp_prefix) if blank_strings else interp_prefix)
            nested_out, next_i = _scan_swift_code(
                src,
                i + len(interp_prefix),
                blank_strings=blank_strings,
                stop_on_rparen=True,
            )
            out.extend(nested_out)
            i = next_i
            continue
        if src.startswith(escape_prefix, i):
            step = min(len(escape_prefix) + 1, n - i)
            seg = src[i : i + step]
            out.append(re.sub(r'[^\n]', ' ', seg) if blank_strings else seg)
            i += step
            continue
        ch = src[i]
        out.append(' ' if (blank_strings and ch != '\n') else ch)
        i += 1
    return out, n


def _scan_swift_code(
    src: str,
    start: int,
    blank_strings: bool,
    stop_on_rparen: bool,
) -> tuple[list[str], int]:
    n = len(src)
    out: list[str] = []
    i = start
    paren_depth = 0
    while i < n:
        if stop_on_rparen:
            if src[i] == '(':
                paren_depth += 1
                out.append('(')
                i += 1
                continue
            if src[i] == ')':
                if paren_depth == 0:
                    out.append(' ' if blank_strings else ')')
                    return out, i + 1
                paren_depth -= 1
                out.append(')')
                i += 1
                continue
        if src.startswith('//', i):
            end = src.find('\n', i + 2)
            skipped = n if end == -1 else end + 1
            out.append(re.sub(r'[^\n]', ' ', src[i:skipped]))
            i = skipped
            continue
        if src.startswith('/*', i):
            skipped = _advance_block_comment(src, i)
            out.append(re.sub(r'[^\n]', ' ', src[i:skipped]))
            i = skipped
            continue
        opened = _swift_string_open(src, i)
        if opened is not None:
            content_start, hashes, is_multiline = opened
            str_out, next_i = _scan_swift_string(
                src,
                i,
                content_start,
                hashes,
                is_multiline,
                blank_strings=blank_strings,
            )
            out.extend(str_out)
            i = next_i
            continue
        out.append(src[i])
        i += 1
    return out, i


def _blank_swift_comments(src: str) -> str:
    out, _ = _scan_swift_code(src, 0, blank_strings=False, stop_on_rparen=False)
    return ''.join(out)


def _blank_swift_comments_and_strings(src: str) -> str:
    out, _ = _scan_swift_code(src, 0, blank_strings=True, stop_on_rparen=False)
    return ''.join(out)


def _find_matching_swift_paren(code_only: str, open_idx: int) -> int | None:
    depth = 1
    i = open_idx + 1
    n = len(code_only)
    while i < n:
        ch = code_only[i]
        if ch == '(':
            depth += 1
        elif ch == ')':
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return None


def _find_matching_delimiter(src: str, open_idx: int, open_ch: str, close_ch: str) -> int:
    n = len(src)
    depth = 1
    i = open_idx + 1
    while i < n and depth > 0:
        skipped = _advance_rust_trivia_or_literal(src, i)
        if skipped is not None:
            i = skipped
            continue
        if src[i] == open_ch:
            depth += 1
        elif src[i] == close_ch:
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n - 1


def _find_matching_delimiter_backward(src: str, close_idx: int, open_ch: str, close_ch: str) -> int:
    depth = 1
    i = close_idx - 1
    while i >= 0 and depth > 0:
        if src[i] == close_ch:
            depth += 1
        elif src[i] == open_ch:
            depth -= 1
            if depth == 0:
                return i
        i -= 1
    return -1


def _is_cfg_test_attribute(attr_src: str) -> bool:
    clean = _blank_rust_comments_and_literals(attr_src).strip()
    m = re.match(r'^cfg\s*\(', clean)
    if not m:
        return False
    close_paren = _find_matching_delimiter(clean, m.end() - 1, '(', ')')
    if clean[close_paren + 1 :].strip():
        return False
    inner = list(clean[m.end() : close_paren])
    while True:
        joined = ''.join(inner)
        nm = re.search(r'\bnot\s*\(', joined)
        if not nm:
            break
        end_not = _find_matching_delimiter(joined, nm.end() - 1, '(', ')')
        for k in range(nm.start(), min(len(inner), end_not + 1)):
            inner[k] = ' '
    return bool(re.search(r'\btest\b', ''.join(inner)))


def _strip_rust_cfg_test(src: str) -> str:
    n = len(src)
    out: list[str] = []
    i = 0
    while i < n:
        skipped = _advance_rust_trivia_or_literal(src, i)
        if skipped is not None:
            out.append(src[i:skipped])
            i = skipped
            continue
        if src.startswith('#[', i):
            close_bracket = _find_matching_delimiter(src, i + 1, '[', ']')
            if _is_cfg_test_attribute(src[i + 2 : close_bracket]):
                item_start = i
                i = close_bracket + 1
                while i < n:
                    skipped = _advance_rust_trivia_or_literal(src, i)
                    if skipped is not None:
                        i = skipped
                        continue
                    if src.startswith('#[', i):
                        i = _find_matching_delimiter(src, i + 1, '[', ']') + 1
                        continue
                    break
                paren_depth = 0
                while i < n:
                    skipped = _advance_rust_trivia_or_literal(src, i)
                    if skipped is not None:
                        i = skipped
                        continue
                    if src[i] == '(':
                        paren_depth += 1
                    elif src[i] == ')':
                        paren_depth = max(0, paren_depth - 1)
                    elif paren_depth == 0 and src[i] == ';':
                        i += 1
                        break
                    elif paren_depth == 0 and src[i] == '{':
                        i = _find_matching_delimiter(src, i, '{', '}') + 1
                        break
                    i += 1
                out.append(re.sub(r'[^\n]', ' ', src[item_start:i]))
                continue
        out.append(src[i])
        i += 1
    return ''.join(out)


def _salted_clean_room_digest(token: str) -> str:
    return hashlib.sha256(_CLEAN_ROOM_HASH_SALT + token.lower().encode('ascii')).hexdigest()


def _iter_hardware_macs(line: str) -> Iterable[str]:
    for m in _MAC_RE.finditer(line):
        if _MAC_OCTET_BEFORE_RE.search(line[: m.start()]) or _MAC_OCTET_AFTER_RE.search(line[m.end() :]):
            continue
        yield m.group(0)


def find_clean_room_leaks(
    rel_path: str,
    text: str,
    *,
    extra_sha1_digests: Iterable[str] = (),
    extra_sha256_prefix_digests: Iterable[str] = (),
) -> list[str]:
    is_md = rel_path.endswith('.md')
    sha1_digests = _BANNED_SHA1_TOKEN_DIGESTS | frozenset(extra_sha1_digests)
    sha256_prefix_digests = _BANNED_SHA256_PREFIX16_DIGESTS | frozenset(extra_sha256_prefix_digests)
    findings: list[str] = []
    for lineno, line in enumerate(text.splitlines(), 1):
        matched: list[str] = [label for label, pat in _CLEAN_ROOM_COMMON_RULES if pat.search(line)]
        if any(
            token.replace(':', '').replace('-', '').lower() not in _ALLOWED_SYNTHETIC_MACS
            for token in _iter_hardware_macs(line)
        ):
            matched.append('hardware serial MAC')
        if any(_salted_clean_room_digest(m.group(1)) in sha1_digests for m in _HEX40_RE.finditer(line)):
            matched.append('private keymap sha1')
        if any(
            _salted_clean_room_digest(m.group(1)[:16]) in sha256_prefix_digests
            for m in _HEX64_RE.finditer(line)
        ):
            matched.append('extracted/private sha256')
        if is_md and _MD_TIMESTAMPED_QA_RUN.search(line):
            matched.append('timestamped QA run dir')
        if matched:
            findings.append(f'{rel_path}:{lineno} [{", ".join(matched)}]: {line.strip()[:120]}')
    return findings


def find_hardcoded_user_paths(rel_path: str, text: str) -> list[str]:
    return [
        f'{rel_path}:{lineno}: {line.strip()}'
        for lineno, line in enumerate(text.splitlines(), 1)
        if _HOME_PATH_RE.search(line)
    ]


def find_forbidden_unix_connect(rel_path: str, text: str) -> list[str]:
    if rel_path == 'crates/mi-ipc/src/lib.rs' or rel_path.endswith('_tests.rs') or '/tests/' in rel_path:
        return []
    prod_text = _blank_rust_comments_and_literals(_strip_rust_cfg_test(text))
    lines = prod_text.splitlines()
    findings: list[str] = []
    seen_lines: set[int] = set()
    for match in _UNIX_CONNECT_RE.finditer(prod_text):
        lineno = prod_text.count('\n', 0, match.start()) + 1
        if lineno not in seen_lines:
            seen_lines.add(lineno)
            findings.append(f'{rel_path}:{lineno}: {lines[lineno - 1].strip()}')
    return findings


def _is_c_abi_extern(prod_text: str, extern_start: int, fn_pos: int) -> bool:
    idx = extern_start + len('extern')
    abi: str | None = None
    while idx < fn_pos:
        ch = prod_text[idx]
        if ch in ' \t\r\n' or prod_text.startswith('//', idx) or prod_text.startswith('/*', idx):
            skipped = _advance_rust_trivia_or_literal(prod_text, idx)
            if skipped is not None:
                idx = skipped
                continue
        if ch == '"':
            end = _advance_quoted_string(prod_text, idx)
            abi = prod_text[idx + 1 : end - 1]
            idx = end
            continue
        idx += 1
    return abi is None or abi in ('C', 'C-unwind')


def _has_ffi_export_prefix(code_text: str, extern_start: int) -> bool:
    pos = extern_start
    has_pub = False
    has_export_attr = False
    while pos > 0:
        while pos > 0 and code_text[pos - 1].isspace():
            pos -= 1
        if pos == 0:
            break
        kw_match = re.search(r'(?:^|[^A-Za-z0-9_])(unsafe|pub)$', code_text[:pos])
        if kw_match:
            if kw_match.group(1) == 'pub':
                has_pub = True
            pos -= len(kw_match.group(1))
            continue
        if code_text[pos - 1] == ')':
            open_paren = _find_matching_delimiter_backward(code_text, pos - 1, '(', ')')
            if open_paren == -1:
                break
            pub_match = re.search(r'(?:^|[^A-Za-z0-9_])pub\s*$', code_text[:open_paren])
            if not pub_match:
                break
            pos = open_paren - len(pub_match.group(0))
            if pub_match.group(0)[0] != 'p':
                pos += 1
            continue
        if code_text[pos - 1] == ']':
            open_bracket = _find_matching_delimiter_backward(code_text, pos - 1, '[', ']')
            if open_bracket <= 0:
                break
            hash_pos = open_bracket - 1
            while hash_pos >= 0 and code_text[hash_pos].isspace():
                hash_pos -= 1
            if hash_pos < 0 or code_text[hash_pos] != '#':
                break
            if re.search(r'\b(?:no_mangle|export_name)\b', code_text[open_bracket + 1 : pos - 1]):
                has_export_attr = True
            pos = hash_pos
            continue
        break
    return has_pub or has_export_attr


def _iter_c_abi_exported_fns(text: str) -> list[tuple[str, str]]:
    prod_text = _strip_rust_cfg_test(text)
    code_text = _blank_rust_comments_and_literals(prod_text)
    exported: list[tuple[str, str]] = []
    for match in _EXTERN_FN_RE.finditer(code_text):
        fn_name = match.group(1)
        fn_pos = code_text.find('fn', match.start(), match.end())
        if not _is_c_abi_extern(prod_text, match.start(), fn_pos):
            continue
        if not _has_ffi_export_prefix(code_text, match.start()):
            continue
        idx = match.end() - 1
        found_body = False
        while idx < len(code_text):
            ch = code_text[idx]
            if ch == '(':
                idx = _find_matching_delimiter(code_text, idx, '(', ')') + 1
                continue
            if ch == '[':
                idx = _find_matching_delimiter(code_text, idx, '[', ']') + 1
                continue
            if ch == ';':
                break
            if ch == '{':
                found_body = True
                break
            idx += 1
        if not found_body:
            continue
        close_idx = _find_matching_delimiter(code_text, idx, '{', '}')
        exported.append((fn_name, code_text[idx : close_idx + 1]))
    return exported


def find_unguarded_ffi_entrypoints(rel_path: str, text: str) -> list[str]:
    return [
        fn_name
        for fn_name, body in _iter_c_abi_exported_fns(text)
        if not _FFI_GUARD_CALL_RE.search(body)
    ]


def find_ffi_export_surface_violations(ffi_sources: dict[str, str]) -> list[str]:
    violations: list[str] = []
    found_by_name: dict[str, list[str]] = {}
    for rel_path, text in sorted(ffi_sources.items()):
        for fn_name, _ in _iter_c_abi_exported_fns(text):
            found_by_name.setdefault(fn_name, []).append(rel_path)
    for fn_name, paths in sorted(found_by_name.items()):
        if len(paths) > 1:
            violations.append(f'duplicate C-ABI export {fn_name} across {", ".join(paths)}')
    found = set(found_by_name)
    for fn_name in sorted(found - _EXPECTED_FFI_EXPORTS):
        violations.append(f'unexpected C-ABI export {fn_name} in {", ".join(found_by_name[fn_name])}')
    for fn_name in sorted(_EXPECTED_FFI_EXPORTS - found):
        violations.append(f'missing required C-ABI export {fn_name}')
    return violations


def _collect_cargo_dep_names(dep_table: object) -> set[str]:
    names: set[str] = set()
    if not isinstance(dep_table, dict):
        return names
    for key, val in dep_table.items():
        names.add(str(key))
        if isinstance(val, dict) and isinstance(val.get('package'), str):
            names.add(val['package'])
    return names


def find_transport_dependency_violations(transport_cargo_toml: str) -> list[str]:
    data = tomllib.loads(transport_cargo_toml)
    found: set[str] = set()
    for section in ('dependencies', 'dev-dependencies', 'build-dependencies'):
        found.update(_collect_cargo_dep_names(data.get(section)))
    target_table = data.get('target')
    if isinstance(target_table, dict):
        for cfg_table in target_table.values():
            if isinstance(cfg_table, dict):
                for section in ('dependencies', 'dev-dependencies', 'build-dependencies'):
                    found.update(_collect_cargo_dep_names(cfg_table.get(section)))
    return [
        f'crates/mi-transport/Cargo.toml must not depend on {dep}'
        for dep in sorted(found & _FORBIDDEN_TRANSPORT_DEPS)
    ]


def find_app_capability_boundary_violations(swift_sources: dict[str, str], info_plist_src: str) -> list[str]:
    violations: list[str] = []
    for rel_path, raw_src in sorted(swift_sources.items()):
        clean_src = _blank_swift_comments(raw_src)
        for lineno, line in enumerate(clean_src.splitlines(), 1):
            for token in _FORBIDDEN_APP_CAPABILITY_TOKENS:
                if token in line:
                    violations.append(f'{rel_path}:{lineno}: forbidden capability reference {token!r}')
    for lineno, line in enumerate(info_plist_src.splitlines(), 1):
        for token in _FORBIDDEN_APP_CAPABILITY_TOKENS:
            if token in line:
                violations.append(f'app/MicroInput/Info.plist:{lineno}: forbidden capability reference {token!r}')
    return violations


def find_crate_isolation_violations(mi_core_cargo: str, ffi_cargo: str, ffi_tree_output: str) -> list[str]:
    violations: list[str] = []
    if 'uniffi' in ffi_cargo:
        violations.append('crates/mi-ffi/Cargo.toml must remain a pure C-ABI staticlib without UniFFI')
    for crate_name in ('espflash', 'serialport'):
        if re.search(rf'(?m)^\s*{crate_name}\s*=', mi_core_cargo):
            violations.append(f'crates/mi-core/Cargo.toml must not depend directly on {crate_name}')
    sanitized_tree = re.sub(r'\s+\((?:/|[A-Za-z]:\\)[^)]*\)', '', ffi_tree_output)
    for forbidden in (
        'mi-bridge',
        'qa-runner',
        'synthetic-backend',
        'test-util',
        'espflash',
        'serialport',
        'firmware-flash',
    ):
        if forbidden in sanitized_tree:
            violations.append(f'default mi-ffi dependency tree must not include {forbidden}')
    return violations


def find_forbidden_tcp_listener(rel_path: str, rust_src: str) -> list[str]:
    if rel_path.endswith('_tests.rs') or rel_path.endswith('/tests.rs') or '/tests/' in rel_path:
        return []
    code_src = _blank_rust_comments_and_literals(_strip_rust_cfg_test(rust_src))
    code_lines = code_src.splitlines()
    violations: list[str] = []
    seen_lines: set[int] = set()
    for match in _TCP_LISTENER_BIND_RE.finditer(code_src):
        lineno = code_src.count('\n', 0, match.start()) + 1
        if lineno not in seen_lines:
            seen_lines.add(lineno)
            violations.append(f'{rel_path}:{lineno}: forbidden TcpListener::bind: {code_lines[lineno - 1].strip()}')
    return violations


def find_forbidden_lsappinfo_spawn(rel_path: str, rust_src: str) -> list[str]:
    if rel_path.endswith('_tests.rs') or rel_path.endswith('/tests.rs') or '/tests/' in rel_path:
        return []
    prod_src = _strip_rust_cfg_test(rust_src)
    violations: list[str] = []
    for match in _LSAPPINFO_SPAWN_RE.finditer(prod_src):
        lineno = prod_src.count('\n', 0, match.start()) + 1
        violations.append(
            f'{rel_path}:{lineno}: forbidden lsappinfo subprocess spawn; use mi_macos::is_bundle_running '
            f'/ NSRunningApplication.runningApplicationsWithBundleIdentifier: instead'
        )
    return violations


def find_forbidden_active_chat_turns_rowid(rel_path: str, rust_src: str) -> list[str]:
    if rel_path.endswith('_tests.rs') or rel_path.endswith('/tests.rs') or '/tests/' in rel_path:
        return []
    prod_src = _strip_rust_cfg_test(rust_src)
    violations: list[str] = []
    for match in _ACTIVE_CHAT_TURNS_ROWID_RE.finditer(prod_src):
        lineno = prod_src.count('\n', 0, match.start()) + 1
        violations.append(
            f'{rel_path}:{lineno}: active_chat_turns is a WITHOUT ROWID table; order by observed_at_ms instead of rowid'
        )
    return violations


def find_swiftui_violations(rel_path: str, text: str) -> list[str]:
    if not rel_path.startswith(('app/MicroInput/Sources/', 'app/MicroInput/Tests/')):
        return []
    # Preserve raw grep hits in comments and fixtures. Blanking preserves
    # offsets, so an import and its module identifier count as a single hit.
    hits = {m.end(): m for m in _SWIFTUI_RE.finditer(text)}
    if 'SwiftUI' in text:
        for match in _SWIFTUI_RE.finditer(_blank_swift_comments(text)):
            hits.setdefault(match.end(), match)
        for match in re.finditer(r'\bSwiftUI\b', _blank_swift_comments_and_strings(text)):
            hits.setdefault(match.end(), match)
    violations = []
    for _, match in sorted(hits.items()):
        lineno = text.count('\n', 0, match.start()) + 1
        violations.append(f'{rel_path}:{lineno}: {match.group()} is forbidden; use native AppKit')
    return violations


def find_forbidden_repeating_subsecond_timer(rel_path: str, swift_src: str) -> list[str]:
    clean_src = _blank_swift_comments(swift_src)
    violations: list[str] = []
    for match in _SUBSECOND_REPEATING_TIMER_RE.finditer(clean_src):
        interval = float(match.group(1))
        if interval < 1.0:
            lineno = clean_src.count('\n', 0, match.start()) + 1
            violations.append(
                f'{rel_path}:{lineno}: forbidden hardcoded sub-second repeating Timer ({interval}s); '
                f'use mi_core_set_wake_callback + mi_core_next_poll_interval_ms adaptive scheduling instead'
            )
    return violations


def find_raw_accessibility_identifier(rel_path: str, swift_src: str) -> list[str]:
    if rel_path == _ACCESSIBILITY_REGISTRY_REL_PATH or rel_path.startswith('app/MicroInput/Tests/'):
        return []
    clean_src = _blank_swift_comments(swift_src)
    code_only = _blank_swift_comments_and_strings(swift_src)
    lines = clean_src.splitlines()
    violations: list[str] = []
    seen_lines: set[int] = set()
    for match in _ACCESSIBILITY_ID_CALL_RE.finditer(code_only):
        open_paren = code_only.find('(', match.start(), match.end())
        if open_paren == -1:
            continue
        close_paren = _find_matching_swift_paren(code_only, open_paren)
        if close_paren is None:
            arg_span = clean_src[open_paren + 1 :]
        else:
            arg_span = clean_src[open_paren + 1 : close_paren]
        has_string_literal = '"' in arg_span
        has_registry_ref = _ACCESSIBILITY_ID_REF_RE.search(arg_span) is not None
        if close_paren is None or has_string_literal or not has_registry_ref:
            lineno = clean_src.count('\n', 0, match.start()) + 1
            if lineno not in seen_lines:
                seen_lines.add(lineno)
                violations.append(
                    f'{rel_path}:{lineno}: raw or non-registry accessibility identifier; '
                    f'use AccessibilityID.* from AccessibilityRegistry.swift: {lines[lineno - 1].strip()}'
                )
    return violations


def run_boundary_checks(root: Path = ROOT) -> None:
    if (root / 'crates/mi-gpui').exists():
        raise AssertionError('Retired crates/mi-gpui directory still exists')
    if (root / 'crates/mi-bridge').exists():
        raise AssertionError('Retired crates/mi-bridge directory still exists')
    if (root / 'crates/mi-ffi/src/bin/uniffi-bindgen.rs').exists():
        raise AssertionError('UniFFI bindgen is forbidden in mi-ffi')

    for ui_file in sorted((root / 'app/MicroInput/Sources/MicroInputUI').glob('*.swift')):
        ui_text = ui_file.read_text(encoding='utf-8')
        if re.search(r'^\s*import\s+(?:Sparkle|ServiceManagement)\b', ui_text, re.MULTILINE):
            raise AssertionError(
                f'{ui_file.relative_to(root)} must not import Sparkle or ServiceManagement'
            )

    ui_and_bridge = '\n'.join(
        p.read_text(encoding='utf-8')
        for crate in ('crates/mi-macos/src', 'crates/mi-core/src', 'crates/mi-ffi/src')
        for p in (root / crate).rglob('*.rs')
    )
    if re.search(r'pub async fn (?:request|rpc|send_report)\b', ui_and_bridge):
        raise AssertionError(
            'raw RPC exposed in UI/bridge crates'
        )

    tracked = subprocess.check_output(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard'],
        cwd=root,
        text=True,
    ).split('\0')
    home_violations: list[str] = []
    clean_room_leaks: list[str] = []
    swiftui_violations: list[str] = []
    # SwiftPM also compiles ignored files inside its target directories.
    swift_paths = {
        path.relative_to(root).as_posix()
        for directory in ('Sources', 'Tests')
        for path in (root / 'app/MicroInput' / directory).rglob('*.swift')
    }
    for rel in sorted(swift_paths.union(tracked)):
        if rel.startswith('.audit/'):
            continue
        path = root / rel
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding='utf-8')
        except UnicodeDecodeError:
            continue
        home_violations.extend(find_hardcoded_user_paths(rel, text))
        swiftui_violations.extend(find_swiftui_violations(rel, text))
        if rel not in ('scripts/check-boundaries.py', 'scripts/tests/test_boundaries_launcher.py'):
            clean_room_leaks.extend(find_clean_room_leaks(rel, text))

    if home_violations:
        raise AssertionError('Hardcoded user home path found:\n  ' + '\n  '.join(home_violations))
    if clean_room_leaks:
        raise AssertionError('Clean-room leak found:\n  ' + '\n  '.join(clean_room_leaks))
    if swiftui_violations:
        raise AssertionError('MicroInput is AppKit-only:\n  ' + '\n  '.join(swiftui_violations))

    gitignore_lines = {line.strip() for line in (root / '.gitignore').read_text(encoding='utf-8').splitlines()}
    if '.scratch/' not in gitignore_lines:
        raise AssertionError('.gitignore must contain .scratch/ clean-room exclusion')

    unix_connect_violations: list[str] = []
    tcp_violations: list[str] = []
    lsappinfo_violations: list[str] = []
    rowid_violations: list[str] = []
    for rust_path in sorted((root / 'crates').glob('*/src/**/*.rs')):
        rel = rust_path.relative_to(root).as_posix()
        rust_text = rust_path.read_text(encoding='utf-8')
        unix_connect_violations.extend(find_forbidden_unix_connect(rel, rust_text))
        tcp_violations.extend(find_forbidden_tcp_listener(rel, rust_text))
        lsappinfo_violations.extend(find_forbidden_lsappinfo_spawn(rel, rust_text))
        rowid_violations.extend(find_forbidden_active_chat_turns_rowid(rel, rust_text))
    if unix_connect_violations:
        raise AssertionError(
            'Non-test UnixStream::connect( is confined to crates/mi-ipc/src/lib.rs:\n  '
            + '\n  '.join(unix_connect_violations)
        )
    if tcp_violations:
        raise AssertionError('Production TcpListener::bind violation:\n  ' + '\n  '.join(tcp_violations))
    if lsappinfo_violations:
        raise AssertionError('Production lsappinfo spawn violation:\n  ' + '\n  '.join(lsappinfo_violations))
    if rowid_violations:
        raise AssertionError('WITHOUT ROWID SQL regression:\n  ' + '\n  '.join(rowid_violations))

    ffi_sources = {
        ffi_path.relative_to(root).as_posix(): ffi_path.read_text(encoding='utf-8')
        for ffi_path in sorted((root / 'crates/mi-ffi/src').rglob('*.rs'))
    }
    ffi_guard_violations = [
        f'{rel}: {fn_name}'
        for rel, ffi_text in sorted(ffi_sources.items())
        for fn_name in find_unguarded_ffi_entrypoints(rel, ffi_text)
    ]
    if ffi_guard_violations:
        raise AssertionError(
            'Every extern "C" entrypoint in crates/mi-ffi/src must wrap its body with ffi_guard(:\n  '
            + '\n  '.join(ffi_guard_violations)
        )
    ffi_surface_violations = find_ffi_export_surface_violations(ffi_sources)
    if ffi_surface_violations:
        raise AssertionError(
            'crates/mi-ffi/src C-ABI export allowlist mismatch:\n  ' + '\n  '.join(ffi_surface_violations)
        )

    transport_dep_violations = find_transport_dependency_violations(
        (root / 'crates/mi-transport/Cargo.toml').read_text(encoding='utf-8')
    )
    if transport_dep_violations:
        raise AssertionError(
            'Crate isolation violation in crates/mi-transport/Cargo.toml:\n  '
            + '\n  '.join(transport_dep_violations)
        )

    all_swift_sources = {
        p.relative_to(root).as_posix(): p.read_text(encoding='utf-8')
        for p in sorted((root / 'app/MicroInput/Sources').rglob('*.swift'))
    }
    app_capability_violations = find_app_capability_boundary_violations(
        all_swift_sources,
        (root / 'app/MicroInput/Info.plist').read_text(encoding='utf-8'),
    )
    if app_capability_violations:
        raise AssertionError(
            'App capability boundary violation:\n  ' + '\n  '.join(app_capability_violations)
        )
    timer_violations = [
        v
        for rel, swift_text in sorted(all_swift_sources.items())
        for v in find_forbidden_repeating_subsecond_timer(rel, swift_text)
    ]
    if timer_violations:
        raise AssertionError(
            'Hardcoded sub-second repeating Swift Timer violation:\n  ' + '\n  '.join(timer_violations)
        )
    raw_ax_id_violations = [
        v
        for rel, swift_text in sorted(all_swift_sources.items())
        for v in find_raw_accessibility_identifier(rel, swift_text)
    ]
    if raw_ax_id_violations:
        raise AssertionError(
            'Raw SwiftUI/AppKit accessibilityIdentifier literal violation:\n  ' + '\n  '.join(raw_ax_id_violations)
        )

    ffi_tree_output = subprocess.check_output(
        ['cargo', 'tree', '-p', 'mi-ffi', '--edges', 'normal', '-e', 'features', '--locked', '--offline'],
        cwd=root,
        text=True,
    )
    crate_isolation_violations = find_crate_isolation_violations(
        (root / 'crates/mi-core/Cargo.toml').read_text(encoding='utf-8'),
        (root / 'crates/mi-ffi/Cargo.toml').read_text(encoding='utf-8'),
        ffi_tree_output,
    )
    if crate_isolation_violations:
        raise AssertionError(
            'Crate isolation violation:\n  ' + '\n  '.join(crate_isolation_violations)
        )

    print('boundaries: PASS')


if __name__ == '__main__':
    run_boundary_checks()
