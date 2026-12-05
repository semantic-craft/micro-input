import base64
from collections.abc import Iterable
import hashlib
import os
from pathlib import Path
import plistlib
import re
import subprocess
import tomllib
from urllib.parse import urlparse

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
_MAC_RE = re.compile(
    r'(?<![0-9A-Za-z])(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}(?![0-9A-Za-z])'
)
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
_CHAR_ESCAPE_RE = re.compile(r"\\(?:['\"\\nrt0]|x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,24}\})'")
_UNIX_CONNECT_RE = re.compile(r'\bUnixStream\s*::\s*connect\s*\(')
_EXTERN_FN_RE = re.compile(r'\bextern(?:\s+(?=[A-Za-z_])|\s+)fn\s+([A-Za-z0-9_]+)\s*(?:<|\()')
_FFI_GUARD_CALL_RE = re.compile(r'\bffi_guard\s*\(')
_EXPECTED_FFI_EXPORTS = frozenset({
    'mi_core_run_qa_from_env',
    'mi_core_acquire_instance_lock',
    'mi_core_release_instance_lock',
    'mi_core_new',
    'mi_core_free',
    'mi_core_project_json',
    'mi_core_dispatch_json',
    'mi_core_poll_json',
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
_TCP_LISTENER_BIND_RE = re.compile(r'\bTcpListener\s*::\s*bind\b')
_PROCESS_COMMAND_RE = re.compile(r'\b(?:Command\s*::\s*new|process\s*::\s*Command)\b')
_SEARCH_CONVERSATIONS_RE = re.compile(r'\bSEARCH_CONVERSATIONS\b')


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


def _advance_rust_trivia_or_literal(src: str, idx: int) -> int | None:
    n = len(src)
    ch = src[idx]
    if ch in ' \t\r\n':
        return idx + 1
    if src.startswith('//', idx):
        end = src.find('\n', idx + 2)
        return n if end == -1 else end + 1
    if src.startswith('/*', idx):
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
    at_ident_boundary = idx == 0 or not _is_ident_char(src[idx - 1])
    if at_ident_boundary:
        raw_prefix_len = 0
        if src[idx : idx + 2] in ('br', 'rb', 'cr', 'rc'):
            raw_prefix_len = 2
        elif ch == 'r':
            raw_prefix_len = 1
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


def find_production_qa_leaks(
    store_src: str,
    status_item_src: str,
    passive_panel_src: str,
    mi_core_cargo: str,
    ffi_tree_output: str,
) -> list[str]:
    findings: list[str] = []
    prod_store = _strip_rust_cfg_test(store_src)
    for token in (
        'current_or_synthetic_device_snapshot',
        'RecordingPassivePanelHost',
        'RecordingStatusItemHost',
        'PushToTalkController::new_simulated',
    ):
        if token in prod_store:
            findings.append(f'crates/mi-core/src/store.rs contains retired production token {token}')
    if 'NoopStatusItemHost' not in _strip_rust_cfg_test(status_item_src):
        findings.append('crates/mi-macos/src/status_item.rs must define and default to NoopStatusItemHost')
    if 'NoopPassivePanelHost' not in _strip_rust_cfg_test(passive_panel_src):
        findings.append('crates/mi-macos/src/passive_panel.rs must define NoopPassivePanelHost')
    for crate_name in ('espflash', 'serialport'):
        if re.search(rf'(?m)^\s*{crate_name}\s*=', mi_core_cargo):
            findings.append(f'crates/mi-core/Cargo.toml must not depend directly on {crate_name}')
    for forbidden in ('mi-bridge', 'qa-runner', 'synthetic-backend', 'test-util'):
        if forbidden in ffi_tree_output:
            findings.append(f'default mi-ffi dependency tree must not include {forbidden}')
    return findings


def _salted_clean_room_digest(token: str) -> str:
    return hashlib.sha256(_CLEAN_ROOM_HASH_SALT + token.lower().encode('ascii')).hexdigest()


def _iter_hardware_macs(line: str) -> Iterable[str]:
    for m in _MAC_RE.finditer(line):
        if _MAC_OCTET_BEFORE_RE.search(line[:m.start()]) or _MAC_OCTET_AFTER_RE.search(line[m.end():]):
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


def find_forbidden_unix_connect(rel_path: str, text: str) -> list[str]:
    if (
        rel_path == 'crates/mi-ipc/src/lib.rs'
        or rel_path.endswith('_tests.rs')
        or '/tests/' in rel_path
    ):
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
            if pub_match.group(0)[0] not in 'p':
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
            attr_body = code_text[open_bracket + 1 : pos - 1]
            if re.search(r'\b(?:no_mangle|export_name)\b', attr_body):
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
            violations.append(
                f'duplicate C-ABI export {fn_name} across {", ".join(paths)}'
            )
    found = set(found_by_name)
    for fn_name in sorted(found - _EXPECTED_FFI_EXPORTS):
        violations.append(
            f'unexpected C-ABI export {fn_name} in {", ".join(found_by_name[fn_name])}'
        )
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


def find_app_capability_boundary_violations(
    swift_sources: dict[str, str],
    info_plist_src: str,
) -> list[str]:
    violations: list[str] = []
    for rel_path, raw_src in sorted(swift_sources.items()):
        clean_src = _blank_swift_comments(raw_src)
        for lineno, line in enumerate(clean_src.splitlines(), 1):
            for token in _FORBIDDEN_APP_CAPABILITY_TOKENS:
                if token in line:
                    violations.append(
                        f'{rel_path}:{lineno}: forbidden hardware/helper capability reference {token!r}'
                    )
    for lineno, line in enumerate(info_plist_src.splitlines(), 1):
        for token in _FORBIDDEN_APP_CAPABILITY_TOKENS:
            if token in line:
                violations.append(
                    f'app/MicroInput/Info.plist:{lineno}: forbidden hardware/helper capability reference {token!r}'
                )
    return violations


def find_forbidden_production_tokens(rel_path: str, rust_src: str) -> list[str]:
    if (
        rel_path.endswith('_tests.rs')
        or rel_path.endswith('/tests.rs')
        or '/tests/' in rel_path
    ):
        return []
    prod_src = _strip_rust_cfg_test(rust_src)
    code_src = _blank_rust_comments_and_literals(prod_src)
    code_lines = code_src.splitlines()
    violations: list[str] = []

    seen_tcp_lines: set[int] = set()
    for match in _TCP_LISTENER_BIND_RE.finditer(code_src):
        lineno = code_src.count('\n', 0, match.start()) + 1
        if lineno not in seen_tcp_lines:
            seen_tcp_lines.add(lineno)
            violations.append(
                f'{rel_path}:{lineno}: forbidden TcpListener::bind in production crate: {code_lines[lineno - 1].strip()}'
            )

    if (
        rel_path == 'crates/mi-core/src/six_layer_runtime.rs'
        or rel_path.startswith('crates/mi-core/src/six_layer_runtime/')
    ):
        seen_cmd_lines: set[int] = set()
        for match in _PROCESS_COMMAND_RE.finditer(code_src):
            lineno = code_src.count('\n', 0, match.start()) + 1
            if lineno not in seen_cmd_lines:
                seen_cmd_lines.add(lineno)
                violations.append(
                    f'{rel_path}:{lineno}: forbidden subprocess invocation in six_layer_runtime: {code_lines[lineno - 1].strip()}'
                )

    if rel_path == 'crates/mi-macos/src/managed_controls.rs':
        for lineno, literal in _iter_rust_string_literals(prod_src):
            if literal == '-b':
                violations.append(
                    f'{rel_path}:{lineno}: forbidden "-b" (open -b) argument in managed_controls.rs'
                )

    if rel_path == 'crates/mi-macos/src/session_navigation.rs':
        seen_search_lines: set[int] = set()
        for match in _SEARCH_CONVERSATIONS_RE.finditer(code_src):
            lineno = code_src.count('\n', 0, match.start()) + 1
            if lineno not in seen_search_lines:
                seen_search_lines.add(lineno)
                violations.append(
                    f'{rel_path}:{lineno}: forbidden SEARCH_CONVERSATIONS in session_navigation.rs'
                )

    return violations


def _advance_swift_trivia_or_string(src: str, idx: int) -> int | None:
    n = len(src)
    ch = src[idx]
    if ch in ' \t\r\n':
        return idx + 1
    if src.startswith('//', idx):
        end = src.find('\n', idx + 2)
        return n if end == -1 else end + 1
    if src.startswith('/*', idx):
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
    if ch == '"':
        return _advance_quoted_string(src, idx)
    return None


def _blank_swift_comments(src: str) -> str:
    n = len(src)
    out: list[str] = []
    i = 0
    while i < n:
        if src.startswith('//', i) or src.startswith('/*', i):
            skipped = _advance_swift_trivia_or_string(src, i)
            assert skipped is not None
            out.append(re.sub(r'[^\n]', ' ', src[i:skipped]))
            i = skipped
            continue
        if src[i] == '"':
            skipped = _advance_quoted_string(src, i)
            out.append(src[i:skipped])
            i = skipped
            continue
        out.append(src[i])
        i += 1
    return ''.join(out)


def _find_swift_matching(src: str, open_idx: int, open_ch: str, close_ch: str) -> int:
    n = len(src)
    depth = 1
    i = open_idx + 1
    while i < n and depth > 0:
        skipped = _advance_swift_trivia_or_string(src, i)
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


def _extract_swift_modifier_chain(src: str, start_idx: int) -> str:
    n = len(src)
    pos = start_idx
    while pos < n and src[pos] in ' \t\r\n':
        pos += 1
    if pos < n and src[pos] == '{':
        pos = _find_swift_matching(src, pos, '{', '}') + 1
    chain_start = pos
    while pos < n:
        ws_pos = pos
        while ws_pos < n:
            if src[ws_pos] in ' \t\r\n':
                ws_pos += 1
            elif src.startswith('//', ws_pos) or src.startswith('/*', ws_pos):
                skipped = _advance_swift_trivia_or_string(src, ws_pos)
                ws_pos = n if skipped is None else skipped
            else:
                break
        if ws_pos >= n or src[ws_pos] != '.':
            break
        pos = ws_pos + 1
        while pos < n and _is_ident_char(src[pos]):
            pos += 1
        while pos < n and src[pos] in ' \t':
            pos += 1
        if pos < n and src[pos] == '(':
            pos = _find_swift_matching(src, pos, '(', ')') + 1
        while pos < n and src[pos] in ' \t':
            pos += 1
        if pos < n and src[pos] == '{':
            pos = _find_swift_matching(src, pos, '{', '}') + 1
    return src[chain_start:pos]


def find_kill_switch_focus_violations(ui_sources: dict[str, str], ui_theme_src: str) -> list[str]:
    violations: list[str] = []
    for rel_path, raw_src in sorted(ui_sources.items()):
        src = _blank_swift_comments(raw_src)
        for match in re.finditer(r'\bToggle\s*\(', src):
            open_paren = match.end() - 1
            close_paren = _find_swift_matching(src, open_paren, '(', ')')
            toggle_args = src[open_paren : close_paren + 1]
            if 'SetExecutionEnabled' not in toggle_args and 'SetHostExecutionEnabled' not in toggle_args:
                continue
            modifier_chain = _extract_swift_modifier_chain(src, close_paren + 1)
            if not re.search(
                r'\.toggleStyle\s*\(\s*NeutralSwitchToggleStyle\s*\([^)]*\ballowsKeyboardFocus\s*:\s*false\b',
                modifier_chain,
            ):
                lineno = src.count('\n', 0, match.start()) + 1
                violations.append(
                    f'{rel_path}:{lineno}: global key-mapping Toggle must specify NeutralSwitchToggleStyle(..., allowsKeyboardFocus: false)'
                )

    clean_theme = _blank_swift_comments(ui_theme_src)
    body_match = re.search(r'\bstruct\s+NeutralSwitchBody\b[^{]*\{', clean_theme)
    if not body_match:
        violations.append('UITheme.swift must define struct NeutralSwitchBody')
        return violations

    body_open = body_match.end() - 1
    body_close = _find_swift_matching(clean_theme, body_open, '{', '}')
    body_src = clean_theme[body_open : body_close + 1]
    if_match = re.search(r'\bif\s+(!)?\s*allowsKeyboardFocus\b[^{]*\{', body_src)
    if not if_match:
        violations.append('UITheme.swift NeutralSwitchBody must branch on allowsKeyboardFocus')
        return violations

    if_open = if_match.end() - 1
    if_close = _find_swift_matching(body_src, if_open, '{', '}')
    if_block = body_src[if_open : if_close + 1]
    else_match = re.match(r'\s*else\s*\{', body_src[if_close + 1 :])
    else_block: str | None = None
    if else_match:
        else_open = if_close + 1 + else_match.end() - 1
        else_close = _find_swift_matching(body_src, else_open, '{', '}')
        else_block = body_src[else_open : else_close + 1]

    non_focus_block = if_block if if_match.group(1) else else_block
    if non_focus_block is None:
        violations.append('UITheme.swift NeutralSwitchBody must implement a non-focus branch for allowsKeyboardFocus == false')
    else:
        for required in ('.onTapGesture', '.contentShape(Rectangle())', '.accessibilityAction'):
            if required not in non_focus_block:
                violations.append(
                    f'UITheme.swift NeutralSwitchBody non-focus branch must include {required}'
                )
        if re.search(r'\bButton\b', non_focus_block):
            violations.append(
                'UITheme.swift NeutralSwitchBody non-focus branch must not wrap switch content in Button'
            )
    return violations


def find_status_item_state_violations(swift_app_src: str) -> list[str]:
    violations: list[str] = []
    clean_app = _blank_swift_comments(swift_app_src)
    tracking_blocks: list[str] = []
    for match in re.finditer(r'\bwithObservationTracking\s*\{', clean_app):
        open_brace = match.end() - 1
        close_brace = _find_swift_matching(clean_app, open_brace, '{', '}')
        tracking_blocks.append(clean_app[open_brace : close_brace + 1])
    if not any('store.statusMenu.hostExecutionEnabled' in block for block in tracking_blocks):
        violations.append(
            'MicroInputApp.swift must observe store.statusMenu.hostExecutionEnabled inside withObservationTracking'
        )
    if 'StatusItemIcon.presentation(' not in clean_app:
        violations.append(
            'MicroInputApp.swift must derive status item icon state via StatusItemIcon.presentation('
        )
    if 'StatusItemIcon.toolTip(' not in clean_app:
        violations.append(
            'MicroInputApp.swift must derive status item tooltip via StatusItemIcon.toolTip('
        )
    return violations


def find_open_main_window_focus_violations(swift_app_src: str) -> list[str]:
    clean_app = _blank_swift_comments(swift_app_src)
    fn_match = re.search(r'\bfunc\s+openMainWindow\s*\(\s*\)[^{]*\{', clean_app)
    if not fn_match:
        return ['MicroInputApp.swift must define func openMainWindow()']
    fn_open = fn_match.end() - 1
    fn_close = _find_swift_matching(clean_app, fn_open, '{', '}')
    fn_body = clean_app[fn_open : fn_close + 1]
    clear_pat = re.compile(r'\bwin\.makeFirstResponder\s*\(\s*nil\s*\)')
    total_clears = len(clear_pat.findall(fn_body))
    violations: list[str] = []
    if total_clears < 2:
        violations.append(
            f'MicroInputApp.swift openMainWindow() must call win.makeFirstResponder(nil) on both reopen and new-window branches (found {total_clears})'
        )
    reopen_match = re.search(r'\bif\s+let\s+win\s*=\s*mainWindow\b[^{]*\{', fn_body)
    if reopen_match:
        reopen_open = reopen_match.end() - 1
        reopen_close = _find_swift_matching(fn_body, reopen_open, '{', '}')
        reopen_branch = fn_body[reopen_open : reopen_close + 1]
        new_window_branch = fn_body[reopen_close + 1 :]
        if not clear_pat.search(reopen_branch):
            violations.append(
                'MicroInputApp.swift openMainWindow() existing-window reopen branch must call win.makeFirstResponder(nil)'
            )
        if not clear_pat.search(new_window_branch):
            violations.append(
                'MicroInputApp.swift openMainWindow() new-window creation branch must call win.makeFirstResponder(nil)'
            )
    return violations


_SCATTERED_ANTIGRAVITY_AX_LABELS: tuple[str, ...] = (
    'Record Audio',
    'Record voice memo',
    'Stop Recording',
    'Stop recording',
    'Start Voice mode',
    'Start Live Chat',
    'End Voice mode',
    'End Live chat',
    'Toggle Side Panel',
    'Toggle sidebar',
    'Open sidebar',
    'Search Conversations',
    'New Conversation in Project',
    'New Conversation in Workspace',
    'New Side Question',
    'Open in external browser',
    'Address bar',
    'Search for content to open',
    'Conversation Log',
    'Agent said',
    'Agent working',
    'You said',
    'Conversation turns',
    'Agent response',
    'User message',
    'Markdown view mode',
    'Stop execution',
    'Archive conversation',
    'Pin conversation',
    'Unpin conversation',
    'See all (',
    'Show less',
    'Project options',
    'Pinned Conversations',
    'Jump to bottom',
    'Scroll to bottom',
    'Scroll to Bottom',
    'Send',
    'Send message',
    'Submit',
    '跳到底部',
    '滚动到底部',
    '发送',
    '发送消息',
    '傳送訊息',
    '提交',
)


def _iter_rust_string_literals(src: str) -> Iterable[tuple[int, str]]:
    n = len(src)
    i = 0
    while i < n:
        ch = src[i]
        if src.startswith('//', i) or src.startswith('/*', i):
            skipped = _advance_rust_trivia_or_literal(src, i)
            i = n if skipped is None else skipped
            continue
        at_ident_boundary = i == 0 or not _is_ident_char(src[i - 1])
        if at_ident_boundary and ch == 'r':
            j = i + 1
            while j < n and src[j] == '#':
                j += 1
            if j < n and src[j] == '"':
                hashes = j - i - 1
                closing = '"' + '#' * hashes
                end = src.find(closing, j + 1)
                if end == -1:
                    break
                yield src.count('\n', 0, i) + 1, src[j + 1 : end]
                i = end + len(closing)
                continue
        if ch == "'":
            skipped = _advance_char_literal_from_quote(src, i)
            if skipped is not None:
                i = skipped
                continue
        if ch == '"':
            end = _advance_quoted_string(src, i)
            yield src.count('\n', 0, i) + 1, src[i + 1 : end - 1]
            i = end
            continue
        i += 1


def find_scattered_antigravity_ax_label_violations(rel_path: str, src: str) -> list[str]:
    if rel_path == 'crates/mi-macos/src/antigravity_ax_labels.rs':
        return []
    prod_src = _strip_rust_cfg_test(src)
    forbidden = frozenset(_SCATTERED_ANTIGRAVITY_AX_LABELS)
    violations: list[str] = []
    for lineno, literal in _iter_rust_string_literals(prod_src):
        if literal in forbidden:
            violations.append(
                f'{rel_path}:{lineno}: scattered Antigravity AX label {literal!r}; route through crates/mi-macos/src/antigravity_ax_labels.rs'
            )
    return violations


def find_unregistered_bilingual_label_sets(ag_labels_src: str) -> list[str]:
    prod_src = _strip_rust_cfg_test(ag_labels_src)
    code_src = _blank_rust_comments_and_literals(prod_src)
    declared: list[str] = [
        match.group(1)
        for match in re.finditer(
            r'\bpub(?:\s*\([^)]*\))?\s+const\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*BilingualLabelSet\b',
            code_src,
        )
    ]
    registry_match = re.search(
        r'\bconst\s+ALL_BILINGUAL_LABEL_SETS\b[^=]*=\s*&?\s*\[',
        code_src,
    )
    if not registry_match:
        return [
            'crates/mi-macos/src/antigravity_ax_labels.rs: missing ALL_BILINGUAL_LABEL_SETS definition'
        ]
    open_bracket = registry_match.end() - 1
    close_bracket = _find_matching_delimiter(code_src, open_bracket, '[', ']')
    registry_body = code_src[open_bracket + 1 : close_bracket]
    registered = set(re.findall(r'&\s*([A-Za-z_][A-Za-z0-9_]*)', registry_body))
    return [
        f'crates/mi-macos/src/antigravity_ax_labels.rs: BilingualLabelSet {name} is missing from ALL_BILINGUAL_LABEL_SETS'
        for name in declared
        if name not in registered
    ]


def find_untranslated_managed_error_codes(core_i18n_src: str) -> list[str]:
    prod_src = _strip_rust_cfg_test(core_i18n_src)
    code_src = _blank_rust_comments_and_literals(prod_src)
    table_match = re.search(r'\bconst\s+CORE_EN_TABLE\b[^=]*=\s*&?\s*\[', code_src)
    if not table_match:
        return ['crates/mi-core/src/i18n.rs: missing CORE_EN_TABLE definition']
    table_open = table_match.end() - 1
    table_close = _find_matching_delimiter(prod_src, table_open, '[', ']')
    table_keys: set[str] = set()
    i = table_open + 1
    while i < table_close:
        skipped = _advance_rust_trivia_or_literal(prod_src, i)
        if skipped is not None:
            i = skipped
            continue
        if prod_src[i] == '(':
            close_tuple = _find_matching_delimiter(prod_src, i, '(', ')')
            first_literal = next(_iter_rust_string_literals(prod_src[i + 1 : close_tuple]), None)
            if first_literal is not None:
                table_keys.add(first_literal[1])
            i = close_tuple + 1
            continue
        i += 1

    fn_match = re.search(r'\bfn\s+localize_managed_error_segment\b[^{]*\{', code_src)
    if not fn_match:
        return ['crates/mi-core/src/i18n.rs: missing fn localize_managed_error_segment']
    fn_open = fn_match.end() - 1
    fn_close = _find_matching_delimiter(prod_src, fn_open, '{', '}')
    fn_code = code_src[fn_open : fn_close + 1]
    fn_prod = prod_src[fn_open : fn_close + 1]

    violations: list[str] = []
    seen_missing: set[str] = set()
    for match in re.finditer(r'=>\s*(?:\{\s*)?Some\s*\(', fn_code):
        open_paren = match.end() - 1
        close_paren = _find_matching_delimiter(fn_prod, open_paren, '(', ')')
        some_arg = fn_prod[open_paren + 1 : close_paren]
        for _, zh in _iter_rust_string_literals(some_arg):
            if zh not in table_keys and zh not in seen_missing:
                seen_missing.add(zh)
                violations.append(
                    f'crates/mi-core/src/i18n.rs: localize_managed_error_segment message {zh!r} is missing from CORE_EN_TABLE'
                )
    return violations


def find_ui_layout_and_modal_contract_violations(
    classic_workbench_src: str,
    board_src: str,
    status_menu_src: str,
) -> list[str]:
    violations: list[str] = []
    if '编辑层灯光' in board_src:
        violations.append(
            'app/MicroInput/Sources/MicroInputUI/CreatorMicroBoardView.swift: '
            'SimpleLightingControlCard must not duplicate "编辑层灯光"; keep it solely on the lighting settings page in ClassicWorkbenchView.swift'
        )
    lighting_btn_count = classic_workbench_src.count('"编辑层灯光"')
    if lighting_btn_count != 1:
        violations.append(
            'app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift: '
            f'Lighting settings page must expose exactly one "编辑层灯光" action (found {lighting_btn_count})'
        )
    if 'ToggleCheatSheet' in status_menu_src:
        violations.append(
            'app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift: '
            'forbidden "ToggleCheatSheet" found in StatusMenuPopoverView; remove the redundant bottom 按键速查 toggle row'
        )
    if '隐藏按键速查' in status_menu_src:
        violations.append(
            'app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift: '
            'forbidden "隐藏按键速查" found in StatusMenuPopoverView; keep the inline cheat sheet always visible without a hide toggle'
        )
    sheet_marker = 'struct LightingEditorSheet: View'
    next_marker = 'struct ReconnectComparisonSheet: View'
    sheet_start = status_menu_src.find(sheet_marker)
    sheet_end = status_menu_src.find(next_marker, sheet_start) if sheet_start != -1 else -1
    if sheet_start == -1 or sheet_end == -1:
        violations.append(
            'app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift: '
            'expected struct LightingEditorSheet: View followed by struct ReconnectComparisonSheet: View'
        )
    else:
        sheet_src = status_menu_src[sheet_start:sheet_end]
        for required_token in (
            'LightingBeginPreview',
            'LightingEndPreview',
            '在键盘上预览',
            '.surfaceButton(.secondary)',
        ):
            if required_token not in sheet_src:
                violations.append(
                    'app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift: '
                    f'LightingEditorSheet must preserve {required_token!r} for the hardware lighting preview button contract'
                )
        if '.tint(' in sheet_src:
            violations.append(
                'app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift: '
                'LightingEditorSheet must not use .tint(; keep the sheet monochrome using .surfaceButton(.secondary)'
            )
    return violations


def run_boundary_checks(root: Path = ROOT) -> None:
    canonical_unknowns = {f'UNKNOWN-{n:02}' for n in range(1, 20)}
    sources = list((root / 'crates').rglob('*.rs'))
    found = set()
    for path in sources:
        found.update(re.findall(r'\b(UNKNOWN-\d+)\b', path.read_text(encoding='utf-8')))
    assert found <= canonical_unknowns, (
        f'Unknown UNKNOWN-NN tokens referenced in crates/: {sorted(found - canonical_unknowns)}'
    )
    unknowns_doc_path = root / 'docs/spec/UNKNOWNS.md'
    if unknowns_doc_path.is_file():
        doc = unknowns_doc_path.read_text(encoding='utf-8')
        documented = set(re.findall(r'^\| (UNKNOWN-\d+) \|', doc, re.MULTILINE))
        assert canonical_unknowns <= documented, (canonical_unknowns - documented)
        assert found <= documented, (found - documented)
    for package, behavior in [
        ('mi-proto', 'production_exit_is_strictly_read_only'),
        ('mi-session', 'production_exit_rejects_forbidden_parameters_without_sending'),
        ('mi-session', 'real_framer_never_writes'),
        ('mi-session', 'encoded_mutation_candidates_cannot_bypass_production_exit'),
        ('mi-session', 'encoded_readonly_requests_never_forward_ambiguous_original_bytes'),
    ]:
        subprocess.run(['cargo', 'test', '--locked', '-p', package, '--lib', behavior], cwd=root, check=True)
    assert not (root / 'crates/mi-gpui').exists(), 'Retired crates/mi-gpui directory still exists'
    assert (root / 'crates/mi-core').exists(), 'Missing crates/mi-core pure Rust kernel'
    assert (root / 'crates/mi-ffi').exists(), 'Missing crates/mi-ffi C-ABI facade'
    assert (root / 'app/MicroInput').exists(), 'Missing app/MicroInput native SwiftUI shell'
    ffi_cargo = (root / 'crates/mi-ffi/Cargo.toml').read_text(encoding='utf-8')
    assert 'uniffi' not in ffi_cargo and not (root / 'crates/mi-ffi/src/bin/uniffi-bindgen.rs').exists(), (
        'crates/mi-ffi must remain a pure C-ABI staticlib without UniFFI dependencies'
    )
    swift_entry_files = sorted(p.name for p in (root / 'app/MicroInput/Sources/MicroInput').glob('*.swift'))
    assert swift_entry_files == ['MicroInputApp.swift'], (
        f'app/MicroInput/Sources/MicroInput must only contain thin host entry MicroInputApp.swift, found: {swift_entry_files}'
    )
    swift_ui_files = sorted((root / 'app/MicroInput/Sources/MicroInputUI').glob('*.swift'))
    assert swift_ui_files, 'Missing SwiftUI source files under app/MicroInput/Sources/MicroInputUI'
    for ui_file in swift_ui_files:
        ui_text = ui_file.read_text(encoding='utf-8')
        assert not re.search(r'^\s*import\s+Sparkle\b', ui_text, re.MULTILINE), (
            f'{ui_file.relative_to(root)} must not import Sparkle; keep Sparkle confined to host target MicroInput'
        )
        assert not re.search(r'^\s*import\s+ServiceManagement\b', ui_text, re.MULTILINE), (
            f'{ui_file.relative_to(root)} must not import ServiceManagement; keep ServiceManagement confined to host target MicroInput'
        )
    ui_and_bridge = '\n'.join(
        p.read_text()
        for crate in ('crates/mi-bridge/src', 'crates/mi-macos/src', 'crates/mi-core/src', 'crates/mi-ffi/src')
        for p in (root / crate).rglob('*.rs')
    )
    assert not re.search(r'pub async fn (?:request|rpc|send_report)\b', ui_and_bridge), 'raw RPC exposed in UI/bridge crates'
    subprocess.run(['cargo', 'test', '--locked', '-p', 'mi-session', '--features', 'synthetic-backend', '--test', 'config_write', 'synthetic_writer_rejects_native_backend_even_when_feature_is_built'], cwd=root, check=True)

    home_pattern = re.compile(r'/Users/(?!(?:example|test|private|Shared)(?:/|["\'\s),]|$))[A-Za-z0-9._-]+')
    tracked = subprocess.check_output(
        ['git', 'ls-files', '--cached', '--others', '--exclude-standard'],
        cwd=root,
        text=True,
    ).splitlines()
    home_violations = []
    for rel in tracked:
        if rel.startswith('.audit/'):
            continue
        path = root / rel
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding='utf-8')
        except UnicodeDecodeError:
            continue
        for lineno, line in enumerate(text.splitlines(), 1):
            if home_pattern.search(line):
                home_violations.append(f'{rel}:{lineno}: {line.strip()}')
    assert not home_violations, (
        'Hardcoded user home path found; resolve via Path.home(), os.environ, or config discovery instead:\n  '
        + '\n  '.join(home_violations)
    )

    residual_patches = sorted(str(p.relative_to(root)) for p in (root / 'integrations').rglob('*.patch'))
    assert not residual_patches, (
        'R-C02 violation: external agent apps must be adapted directly from Micro Input without third-party .patch files:\n  '
        + '\n  '.join(residual_patches)
    )

    run_src = (root / 'scripts/run').read_text(encoding='utf-8')
    assert (
        'argparse.ArgumentParser' in run_src
        and '__CFBundleIdentifier' in run_src
        and "'--verify' in sys.argv" not in run_src
        and "'-u', str(app)" in run_src
        and 'symlinks=True' in run_src
    ), (
        'R-C05 violation in scripts/run: use argparse.ArgumentParser(allow_abbrev=False) with --list/--kill, strip __CFBundleIdentifier, '
        'copy app bundles with symlinks=True, and unregister QA app bundles from LaunchServices on cleanup'
    )
    swift_app_src = (root / 'app/MicroInput/Sources/MicroInput/MicroInputApp.swift').read_text(encoding='utf-8')
    swift_lock_pos = swift_app_src.find('mi_core_acquire_instance_lock(')
    swift_menu_pos = swift_app_src.find('setupStatusItem()')
    assert swift_lock_pos != -1 and swift_menu_pos != -1 and swift_lock_pos < swift_menu_pos, (
        'R-C05 violation in app/MicroInput/Sources/MicroInput/MicroInputApp.swift: '
        'AppDelegate.init() must acquire mi_core_acquire_instance_lock before setupStatusItem()'
    )
    rust_exec_src = (root / 'crates/mi-macos/src/executor.rs').read_text(encoding='utf-8')
    rust_exec_prod = rust_exec_src.split('\n#[cfg(test)]\nmod tests', 1)[0]
    assert rust_exec_prod.count('AXIsProcessTrustedWithOptions') == 2, (
        'R-C05 violation in crates/mi-macos/src/executor.rs: '
        'AXIsProcessTrustedWithOptions must only appear in its extern declaration and open_accessibility_settings'
    )

    core_bridge_src = (root / 'app/MicroInput/Sources/MicroInputUI/CoreBridge.swift').read_text(encoding='utf-8')
    assert (
        '@Observable' in core_bridge_src
        and '@ObservationIgnored public private(set) var model: ProjectionModel' in core_bridge_src
        and 'ObservableObject' not in core_bridge_src
        and '@Published' not in core_bridge_src
    ), (
        'R-C06 violation in app/MicroInput/Sources/MicroInputUI/CoreBridge.swift: '
        'CoreStore must use @Observable with @ObservationIgnored model and Equatable-gated domain slices; '
        'do not use ObservableObject or @Published var model'
    )
    for view_name in (
        'WorkbenchRootView.swift',
        'ClassicWorkbenchView.swift',
        'CreatorMicroBoardView.swift',
        'InlineInspectorView.swift',
        'ModalsAndStatusMenuView.swift',
        'SoftwareUpdate.swift',
    ):
        view_src = (root / 'app/MicroInput/Sources/MicroInputUI' / view_name).read_text(encoding='utf-8')
        assert (
            '@ObservedObject' not in view_src
            and 'store.model' not in view_src
            and 'let model: ProjectionModel' not in view_src
        ), (
            f'R-C06 violation in app/MicroInput/Sources/MicroInputUI/{view_name}: '
            'SwiftUI views must read fine-grained domain slices (store.header, store.sidebar, store.canvas, '
            'store.sessionStrip, store.inspector, store.statusMenu, store.overlay, store.footer) instead of '
            '@ObservedObject, store.model, or passing monolithic ProjectionModel'
        )
    ffi_lib_src = (root / 'crates/mi-ffi/src/lib.rs').read_text(encoding='utf-8')
    assert 'store.projection_generation() == before_gen' in ffi_lib_src, (
        'R-C06 violation in crates/mi-ffi/src/lib.rs: '
        'mi_core_dispatch_json must short-circuit with null when store.projection_generation() is unchanged'
    )
    poll_bodies = {
        name: body for name, body in _iter_c_abi_exported_fns(ffi_lib_src)
    }
    poll_body = poll_bodies.get('mi_core_poll_json', '')
    assert (
        'store.poll_hardware_events()' in poll_body
        and 'ptr::null_mut()' in poll_body
        and bool(re.search(r'\bif\s+!?\s*store\.poll_hardware_events\s*\(\s*\)', poll_body))
    ), (
        'R-C06 violation in crates/mi-ffi/src/lib.rs: '
        'mi_core_poll_json must gate serialization on store.poll_hardware_events() and return ptr::null_mut() when unchanged'
    )

    for view_path in sorted((root / 'app/MicroInput/Sources/MicroInputUI').glob('*.swift')):
        lines = view_path.read_text(encoding='utf-8').splitlines()
        for idx, line in enumerate(lines):
            if '.buttonStyle(.plain)' in line or '.onTapGesture' in line:
                window_start = max(0, idx - 25)
                window_end = min(len(lines), idx + 6)
                window_text = '\n'.join(lines[window_start:window_end])
                assert '.contentShape(Rectangle())' in window_text, (
                    f'R-C07 violation in {view_path.relative_to(root)}:{idx + 1}: '
                    'every .buttonStyle(.plain) and .onTapGesture control must attach .contentShape(Rectangle()) '
                    'so edge/spacer clicks within the control bounds are never dead zones'
                )

    inspector_src = (root / 'app/MicroInput/Sources/MicroInputUI/InlineInspectorView.swift').read_text(encoding='utf-8')
    assert (
        'ScrollViewReader' in inspector_src
        and 'scrollTo("inspector-scroll-top"' in inspector_src
        and inspector_src.count('.id(') >= 2
        and inspector_src.count('.onSubmit') >= 2
    ), (
        'R-C07 violation in app/MicroInput/Sources/MicroInputUI/InlineInspectorView.swift: '
        'CreatorMicroInlineInspectorView must bind .id(...) on slot/layer headers, reset scroll via ScrollViewReader, '
        'and attach .onSubmit handlers to search TextFields'
    )

    store_prod_paths = [root / 'crates/mi-core/src/store.rs'] + [
        p
        for p in sorted((root / 'crates/mi-core/src/store').rglob('*.rs'))
        if not p.name.endswith('tests.rs')
    ]
    store_src = '\n'.join(
        _strip_rust_cfg_test(p.read_text(encoding='utf-8')) for p in store_prod_paths
    )
    assert 'inspector_search_active' in store_src, (
        'R-C07 violation in crates/mi-core/src/store: '
        'consume_physical_input_event must guard selected_surface auto-follow with !inspector_search_active '
        'so hardware key events do not hijack InlineInspectorView focus during active search/recording'
    )

    assert (
        'func applicationDockMenu(' in swift_app_src
        and 'win.isMiniaturized' in swift_app_src
        and 'win.deminiaturize(' in swift_app_src
        and 'applicationShouldHandleReopen(' in swift_app_src
        and 'applicationIconImage' in swift_app_src
    ), (
        'R-C07 violation in app/MicroInput/Sources/MicroInput/MicroInputApp.swift: '
        'AppDelegate must implement applicationDockMenu, deminiaturize minimized windows in openMainWindow/reopen, '
        'and set NSApp.applicationIconImage from AppIcon.icns'
    )

    info_plist_src = (root / 'app/MicroInput/Info.plist').read_text(encoding='utf-8')
    build_src = (root / 'scripts/build').read_text(encoding='utf-8')
    assert '<key>CFBundleIconFile</key>' in info_plist_src and '<string>AppIcon</string>' in info_plist_src and 'AppIcon.icns' in build_src, (
        'R-C07 violation: app/MicroInput/Info.plist and scripts/build must package and declare AppIcon.icns'
    )
    info_plist_data = plistlib.loads(info_plist_src.encode('utf-8'))
    assert info_plist_data.get('CFBundleIdentifier') == 'craft.semantic.micro-input.dev', (
        'Info.plist CFBundleIdentifier must remain craft.semantic.micro-input.dev to preserve macOS TCC grants'
    )
    parsed_feed = urlparse(str(info_plist_data.get('SUFeedURL', '')))
    assert parsed_feed.scheme == 'https' and bool(parsed_feed.netloc), (
        'Info.plist SUFeedURL must declare an HTTPS appcast feed URL with non-empty host'
    )
    decoded_ed_key = base64.b64decode(str(info_plist_data.get('SUPublicEDKey', '')), validate=True)
    assert len(decoded_ed_key) == 32, (
        'Info.plist SUPublicEDKey must be a valid 32-byte base64 Ed25519 public key'
    )
    assert (root / 'LICENSE').is_file() and 'MIT License' in (root / 'LICENSE').read_text(encoding='utf-8'), (
        'Repository root must contain MIT LICENSE file'
    )

    projection_src = (root / 'crates/mi-core/src/store/projection.rs').read_text(encoding='utf-8')
    for forbidden in (
        'WorkbenchStore', 'NativeOwnershipController', 'PushToTalkController',
        'AppBundleCache', 'DeviceSession', 'RunningSixLayer', 'Instant::now',
        '.elapsed(', '.load(Ordering', 'std::fs', 'self.panel_host', 'self.status_item_host',
    ):
        assert forbidden not in projection_src, (
            f'R-C08 violation in crates/mi-core/src/store/projection.rs: {forbidden} is a runtime capability; '
            'projection must read captured value inputs only'
        )
    assert 'UnboundedSender<HardwareLoopEvent>' not in store_src and 'UnboundedReceiver<HardwareLoopEvent>' not in store_src, (
        'R-C08 violation: Workbench hardware ingress must remain bounded with independent loss/control delivery'
    )

    six_layer_runtime_prod_paths = [root / 'crates/mi-core/src/six_layer_runtime.rs'] + [
        p
        for p in sorted((root / 'crates/mi-core/src/six_layer_runtime').rglob('*.rs'))
        if not p.name.endswith('tests.rs')
    ]
    six_layer_runtime_src = '\n'.join(
        _strip_rust_cfg_test(p.read_text(encoding='utf-8')) for p in six_layer_runtime_prod_paths
    )
    assert 'LiveHostActionExecutor::new' not in six_layer_runtime_src and '.driver()' not in store_src, (
        'R-C08 violation: six-layer and UI host actions must share the Store executor admission/cleanup boundary'
    )
    assert 'executor.execute_when(' in six_layer_runtime_src and 'executor.execute(' not in six_layer_runtime_src, (
        'R-C08 violation: six-layer admission must be checked inside the executor effect lock'
    )

    for view_path in sorted((root / 'app/MicroInput/Sources/MicroInputUI').glob('*.swift')):
        rel_view = view_path.relative_to(root)
        lines = view_path.read_text(encoding='utf-8').splitlines()
        for idx, line in enumerate(lines):
            assert '.controlSize(.mini)' not in line, (
                f'R-C09 violation in {rel_view}:{idx + 1}: .controlSize(.mini) is forbidden; use SurfaceButtonStyle or SelectDropdown'
            )
            assert '.buttonStyle(.borderedProminent)' not in line and '.buttonStyle(.bordered)' not in line, (
                f'R-C09 violation in {rel_view}:{idx + 1}: system .bordered/.borderedProminent button styles are forbidden; use SurfaceButtonStyle'
            )
            if re.search(r'\bPicker\s*\(', line):
                picker_window = '\n'.join(lines[idx : min(len(lines), idx + 21)])
                assert '.pickerStyle(.segmented)' in picker_window, (
                    f'R-C09 violation in {rel_view}:{idx + 1}: non-segmented Picker is forbidden; use SelectDropdown'
                )
            if '.buttonStyle(.plain)' in line:
                focus_window = '\n'.join(lines[max(0, idx - 5) : min(len(lines), idx + 6)])
                assert '.focusEffectDisabled(' in focus_window, (
                    f'R-C09 violation in {rel_view}:{idx + 1}: every .buttonStyle(.plain) control must attach .focusEffectDisabled()'
                )

    forbidden_radial_copy = ('径向菜单', '摇杆菜单', '摇杆径向菜单')
    ui_and_core_paths = (
        sorted((root / 'app/MicroInput/Sources/MicroInput').glob('*.swift'))
        + sorted((root / 'app/MicroInput/Sources/MicroInputUI').glob('*.swift'))
        + sorted((root / 'crates/mi-macos/src').rglob('*.rs'))
        + sorted((root / 'crates/mi-core/src').rglob('*.rs'))
        + sorted((root / 'crates/mi-model/src').rglob('*.rs'))
        + sorted((root / 'crates/mi-ffi/src').rglob('*.rs'))
    )
    for src_path in ui_and_core_paths:
        src_text = src_path.read_text(encoding='utf-8')
        for term in forbidden_radial_copy:
            assert term not in src_text, (
                f'R-C10 violation in {src_path.relative_to(root)}: forbidden legacy term {term!r}; '
                'use single-source 轮盘菜单 naming (WorkbenchDestination.radial / PassivePanelFrameSpec::RADIAL_TITLE)'
            )
    classic_workbench_src = (root / 'app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift').read_text(encoding='utf-8')
    status_menu_src = (root / 'app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift').read_text(encoding='utf-8')
    assert 'case radial = "轮盘菜单"' in classic_workbench_src, (
        'R-C10 violation in app/MicroInput/Sources/MicroInputUI/ClassicWorkbenchView.swift: '
        'WorkbenchDestination.radial must declare rawValue "轮盘菜单"'
    )
    assert 'WorkbenchDestination.radial.rawValue' in status_menu_src, (
        'R-C10 violation in app/MicroInput/Sources/MicroInputUI/ModalsAndStatusMenuView.swift: '
        'StatusMenuPopoverView must reference WorkbenchDestination.radial.rawValue as single source of truth'
    )

    forbidden_ui_auto_follow = (
        '跟随前台应用切换方案',
        '切换软件时自动切换方案',
        '自动跟随前台软件',
        'SetAutoFollow',
        'SetAutoFollowEnabled',
        'ResumeAutoFollow',
        'ToggleAutoFollowPause',
        'AppProfileLink',
        'EnsureDefaultAgentLinks',
        'autoFollowEnabled',
        'manualOverride',
        'autoSwitchState',
        '手动模式',
        '暂停自动切换',
        '恢复自动跟随',
        '跟随前台应用',
    )
    for swift_dir in ('app/MicroInput/Sources', 'app/MicroInput/Tests'):
        for view_path in sorted((root / swift_dir).rglob('*.swift')):
            view_text = view_path.read_text(encoding='utf-8')
            for term in forbidden_ui_auto_follow:
                assert term not in view_text, (
                    f'R-C11 violation in {view_path.relative_to(root)}: retired foreground auto-follow symbol/copy {term!r}'
                )

    forbidden_rust_auto_follow = (
        'AutoSwitchState',
        'AutoFollow',
        'SetAutoFollow',
        'SetAutoFollowEnabled',
        'ResumeAutoFollow',
        'ToggleAutoFollowPause',
        'AppProfileLink',
        'EnsureDefaultAgentLinks',
        'ensure_default_agent_links',
        'auto_follow_enabled',
        'manual_override',
        'app_profile_links',
        '跟随前台应用',
        '暂停自动切换',
        '恢复自动跟随',
    )
    for rust_dir in ('crates/mi-core/src', 'crates/mi-macos/src', 'crates/mi-ffi/src', 'crates/mi-model/src'):
        for rust_path in sorted((root / rust_dir).rglob('*.rs')):
            rel = rust_path.relative_to(root).as_posix()
            if rel == 'crates/mi-model/src/storage.rs':
                continue
            rust_text = rust_path.read_text(encoding='utf-8')
            if rel == 'crates/mi-model/src/storage/routing.rs':
                rust_text = rust_text.split('#[cfg(test)]', 1)[0]
            for term in forbidden_rust_auto_follow:
                assert term not in rust_text, (
                    f'R-C11 violation in {rel}: retired foreground auto-follow symbol/field {term!r}'
                )

    storage_src = (root / 'crates/mi-model/src/storage.rs').read_text(encoding='utf-8')
    assert 'fn discard_retired_preference_field' in storage_src and '#[serde(deny_unknown_fields)]' in storage_src, (
        'R-C11 violation in crates/mi-model/src/storage.rs: '
        'must retain discard_retired_preference_field and #[serde(deny_unknown_fields)] for legacy workbench.preferences.json'
    )
    serde_attrs = re.findall(r'#\[serde\(([^]]+)\)\]', storage_src)
    for retired_field in ('auto_follow_enabled', 'manual_override', 'app_profile_links'):
        assert sum(
            1
            for attr in serde_attrs
            if f'rename = "{retired_field}"' in attr
            and 'deserialize_with = "discard_retired_preference_field"' in attr
            and 'skip_serializing' in attr
        ) >= 2, (
            f'R-C11 violation in crates/mi-model/src/storage.rs: '
            f'retired preference field {retired_field!r} must retain skip_serializing and discard_retired_preference_field '
            'on both HostPreferencesV1 and HostPreferences so legacy workbench.preferences.json loads without failing #[serde(deny_unknown_fields)]'
        )

    forbidden_retired_docs = (
        'docs/pstack-relay.md',
        'docs/implementation-plan.md',
        'docs/designs/app-following-and-hud.md',
        'docs/verification/app-following-and-hud.md',
        'docs/designs/input-protocol-reconstruction.md',
        'docs/designs/host-execution-and-agent-presets.md',
        'docs/designs/device-write-and-rgb.md',
        'docs/spec/EVIDENCE.md',
        'docs/spec/BUILD_PROMPT.md',
        'docs/protocol-vectors.json',
        'docs/designs/creator-micro-workbench.md',
        'docs/designs/hardware-acceptance.md',
        'docs/designs/host-input-latency.md',
        'docs/verification/desktop-agent-controls.md',
        'docs/verification/push-to-talk.md',
    )
    for rel_doc in forbidden_retired_docs:
        assert not (root / rel_doc).exists(), (
            f'R-C12 violation: retired document {rel_doc} must not exist'
        )

    for rel_md in subprocess.check_output(['git', 'ls-files', '*.md'], cwd=root, text=True).splitlines():
        md_path = root / rel_md
        if not md_path.is_file():
            continue
        md_text = md_path.read_text(encoding='utf-8')
        md_stripped = re.sub(r'```.*?```', '', md_text, flags=re.DOTALL)
        md_stripped = re.sub(r'`[^`\n]+`', '', md_stripped)
        for match in re.finditer(r'!?\[[^\]]*\]\(([^)]+)\)', md_stripped):
            raw = match.group(1)
            if raw.startswith(('http://', 'https://', 'mailto:', '#', 'file://')):
                continue
            target_part = raw.strip().split()[0].split('#', 1)[0]
            if not target_part:
                continue
            resolved = (md_path.parent / target_part).resolve()
            assert resolved.exists() and (resolved == root or root in resolved.parents), (
                f'R-C12 violation in {rel_md}: broken relative link {raw!r}'
            )

    verify_hw_src = (root / 'scripts/verify-hardware').read_text(encoding='utf-8')
    assert (
        'app_to_launch = ROOT / "target" / "MicroInput.app"' in verify_hw_src
        and 'subprocess.Popen' in verify_hw_src
        and '["open", "-g"' not in verify_hw_src
        and '"rsync"' not in verify_hw_src
        and 'installed_app' not in verify_hw_src
    ), (
        'R-C13 violation in scripts/verify-hardware: '
        'hardware verification must launch ROOT / "target" / "MicroInput.app" directly via Popen without open -g or rsyncing into /Applications/Micro Input.app'
    )

    install_app_path = root / 'scripts/install-app'
    assert install_app_path.is_file() and os.access(install_app_path, os.X_OK), (
        'R-C13 violation: scripts/install-app must exist and be executable'
    )
    install_app_src = install_app_path.read_text(encoding='utf-8')
    install_app_fn_src = install_app_src.split('def install_app(', 1)[1].split('def parse_args(', 1)[0]
    tcc_reset_pos = install_app_fn_src.find("'tccutil'")
    replace_pos = install_app_fn_src.find('atomic_replace_bundle(')
    assert (
        'Developer ID Application:' in install_app_src
        and '--allow-dev' in install_app_src
        and 'spctl' in install_app_src
        and 'tccutil' in install_app_src
        and 'codesign' in install_app_src
        and tcc_reset_pos != -1
        and replace_pos != -1
        and tcc_reset_pos < replace_pos
    ), (
        'R-C13 violation in scripts/install-app: '
        'must enforce Developer ID Application unless --allow-dev and reset TCC before atomic_replace_bundle'
    )

    release_macos_src = (root / 'scripts/release-macos').read_text(encoding='utf-8')
    assert "'--install'" in release_macos_src and 'scripts/install-app' in release_macos_src, (
        'R-C13 violation in scripts/release-macos: must wire --install to scripts/install-app'
    )

    open_ax_slice = rust_exec_prod.split('impl HostOsDriver for MacOsSystemDriver', 1)[1].split('fn open_application(', 1)[0]
    assert (
        'fn open_accessibility_settings(&self)' in open_ax_slice
        and 'AXIsProcessTrustedWithOptions' in open_ax_slice
    ), (
        'R-C13 violation in crates/mi-macos/src/executor.rs: '
        'MacOsSystemDriver::open_accessibility_settings must call AXIsProcessTrustedWithOptions'
    )

    clean_room_leaks: list[str] = []
    for rel in tracked:
        if rel in ('scripts/check-boundaries.py', 'scripts/tests/test_boundaries_launcher.py') or rel.startswith('.audit/'):
            continue
        path = root / rel
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding='utf-8')
        except UnicodeDecodeError:
            continue
        clean_room_leaks.extend(find_clean_room_leaks(rel, text))
    assert not clean_room_leaks, (
        'R-C14 violation: private/extracted material leak found in docs or source:\n  '
        + '\n  '.join(clean_room_leaks)
    )

    unix_connect_violations: list[str] = []
    for rust_path in sorted((root / 'crates').glob('*/src/**/*.rs')):
        rel = rust_path.relative_to(root).as_posix()
        unix_connect_violations.extend(
            find_forbidden_unix_connect(rel, rust_path.read_text(encoding='utf-8'))
        )
    assert not unix_connect_violations, (
        'R-C14 violation: non-test UnixStream::connect( is confined to crates/mi-ipc/src/lib.rs:\n  '
        + '\n  '.join(unix_connect_violations)
    )

    ffi_sources = {
        ffi_path.relative_to(root).as_posix(): ffi_path.read_text(encoding='utf-8')
        for ffi_path in sorted((root / 'crates/mi-ffi/src').rglob('*.rs'))
    }
    ffi_guard_violations: list[str] = []
    for rel, ffi_text in sorted(ffi_sources.items()):
        for fn_name in find_unguarded_ffi_entrypoints(rel, ffi_text):
            ffi_guard_violations.append(f'{rel}: {fn_name}')
    assert not ffi_guard_violations, (
        'R-C14 violation: every extern "C" entrypoint in crates/mi-ffi/src must wrap its body with ffi_guard(:\n  '
        + '\n  '.join(ffi_guard_violations)
    )
    ffi_surface_violations = find_ffi_export_surface_violations(ffi_sources)
    assert not ffi_surface_violations, (
        'R-C14 violation: crates/mi-ffi/src C-ABI export allowlist mismatch:\n  '
        + '\n  '.join(ffi_surface_violations)
    )

    transport_dep_violations = find_transport_dependency_violations(
        (root / 'crates/mi-transport/Cargo.toml').read_text(encoding='utf-8')
    )
    assert not transport_dep_violations, (
        'Crate isolation violation in crates/mi-transport/Cargo.toml:\n  '
        + '\n  '.join(transport_dep_violations)
    )

    all_swift_sources = {
        p.relative_to(root).as_posix(): p.read_text(encoding='utf-8')
        for p in sorted((root / 'app/MicroInput/Sources').rglob('*.swift'))
    }
    app_capability_violations = find_app_capability_boundary_violations(
        all_swift_sources,
        info_plist_src,
    )
    assert not app_capability_violations, (
        'App capability boundary violation:\n  '
        + '\n  '.join(app_capability_violations)
    )

    prod_token_violations: list[str] = []
    for rust_path in sorted((root / 'crates').glob('*/src/**/*.rs')):
        rel = rust_path.relative_to(root).as_posix()
        prod_token_violations.extend(
            find_forbidden_production_tokens(rel, rust_path.read_text(encoding='utf-8'))
        )
    assert not prod_token_violations, (
        'Production runtime isolation violation:\n  '
        + '\n  '.join(prod_token_violations)
    )

    gitignore_lines = {
        line.strip()
        for line in (root / '.gitignore').read_text(encoding='utf-8').splitlines()
    }
    assert '.scratch/' in gitignore_lines, (
        'R-C14 violation: .gitignore must contain .scratch/ clean-room exclusion'
    )

    ffi_tree_output = subprocess.check_output(
        ['cargo', 'tree', '-p', 'mi-ffi', '--edges', 'normal', '-e', 'features', '--locked', '--offline'],
        cwd=root,
        text=True,
    )
    prod_qa_leaks = find_production_qa_leaks(
        store_src,
        (root / 'crates/mi-macos/src/status_item.rs').read_text(encoding='utf-8'),
        (root / 'crates/mi-macos/src/passive_panel.rs').read_text(encoding='utf-8'),
        (root / 'crates/mi-core/Cargo.toml').read_text(encoding='utf-8'),
        ffi_tree_output,
    )
    assert not prod_qa_leaks, (
        'Production isolation violation (synthetic/QA/flash/recording host leak):\n  '
        + '\n  '.join(prod_qa_leaks)
    )

    ui_sources = {
        p.relative_to(root).as_posix(): p.read_text(encoding='utf-8')
        for p in sorted((root / 'app/MicroInput/Sources/MicroInputUI').glob('*.swift'))
    }
    assert 'SetExecutionEnabled' in classic_workbench_src and 'SetHostExecutionEnabled' in status_menu_src, (
        'R-C15 violation: expected global key-mapping kill-switch Toggles in ClassicWorkbenchView.swift and ModalsAndStatusMenuView.swift'
    )
    rc15_violations = (
        find_kill_switch_focus_violations(
            ui_sources,
            ui_sources['app/MicroInput/Sources/MicroInputUI/UITheme.swift'],
        )
        + find_status_item_state_violations(swift_app_src)
        + find_open_main_window_focus_violations(swift_app_src)
    )
    assert not rc15_violations, (
        'R-C15 violation (global key-mapping kill-switch focus isolation and paused status item state):\n  '
        + '\n  '.join(rc15_violations)
    )

    ui_contract_violations = find_ui_layout_and_modal_contract_violations(
        classic_workbench_src,
        ui_sources['app/MicroInput/Sources/MicroInputUI/CreatorMicroBoardView.swift'],
        status_menu_src,
    )
    assert not ui_contract_violations, (
        'UI layout and modal contract violation:\n  '
        + '\n  '.join(ui_contract_violations)
    )

    ag_labels_path = root / 'crates/mi-macos/src/antigravity_ax_labels.rs'
    assert ag_labels_path.is_file(), (
        'R-C16 violation: missing single-source bilingual registry crates/mi-macos/src/antigravity_ax_labels.rs'
    )
    ag_labels_src = ag_labels_path.read_text(encoding='utf-8')
    assert (
        'struct BilingualLabelSet' in ag_labels_src
        and 'ALL_BILINGUAL_LABEL_SETS' in ag_labels_src
    ), (
        'R-C16 violation: crates/mi-macos/src/antigravity_ax_labels.rs must define struct BilingualLabelSet and ALL_BILINGUAL_LABEL_SETS'
    )
    rc16_violations: list[str] = find_unregistered_bilingual_label_sets(ag_labels_src)
    for macos_path in sorted((root / 'crates/mi-macos/src').rglob('*.rs')):
        rel = macos_path.relative_to(root).as_posix()
        rc16_violations.extend(
            find_scattered_antigravity_ax_label_violations(
                rel, macos_path.read_text(encoding='utf-8')
            )
        )
    assert not rc16_violations, (
        'R-C16 violation (Antigravity AX label registry / scattered labels):\n  '
        + '\n  '.join(rc16_violations)
    )

    core_i18n_src = (root / 'crates/mi-core/src/i18n.rs').read_text(encoding='utf-8')
    i18n_violations = find_untranslated_managed_error_codes(core_i18n_src)
    assert not i18n_violations, (
        'Managed error i18n violation (localize_managed_error_segment entries missing from CORE_EN_TABLE):\n  '
        + '\n  '.join(i18n_violations)
    )

    print('UNKNOWN inventory and read-only/no-send boundaries: PASS')


if __name__ == '__main__':
    run_boundary_checks()
