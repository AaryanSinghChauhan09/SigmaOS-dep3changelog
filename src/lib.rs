#![forbid(unsafe_code)]
//! dep3changelog-compatible DEP3 patch-header changelog updater — a
//! faithful port of the devscripts Perl script, including Getopt::Long
//! semantics, Perl truthiness, unanchored field regexes, and the
//! `system('dch', ...)` delegation.

use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};

fn progname(argv0: &str) -> String {
    argv0.rsplit('/').next().unwrap_or(argv0).to_string()
}

fn usage(prog: &str) -> String {
    format!(
        "Usage: {prog} patch [patch...] [options] [-- [dch options]]\nOptions:\n   --help, -h\n         Display this help message and exit\n  --version\n         Display version information\n  Additional options specified after -- are passed to dch.\n"
    )
}

fn version(prog: &str) -> String {
    format!(
        "This is {prog}, from the Debian devscripts package, version 2.23.7ubuntu0.2\nThis code is copyright 2010 by Steve Langasek, all rights reserved.\nThis program comes with ABSOLUTELY NO WARRANTY.\nYou are free to redistribute this code under the terms of the\nGNU General Public License, version 2 or later.\n"
    )
}

fn die_getopt(prog: &str, msg: &str) -> i32 {
    let _ = writeln!(io::stderr(), "{}", msg);
    let _ = writeln!(
        io::stderr(),
        "Usage: {} patch [... patch] [-- [dch options]]",
        prog
    );
    let _ = writeln!(io::stderr(), "Run {} --help for more details", prog);
    255
}

/// Getopt::Long auto-abbreviation over the long-option namespace.
/// Both `--name` and (via getopt_compat) `-name` resolve here.
fn resolve_long(name: &str) -> Result<&'static str, String> {
    let longs = ["help", "version"];
    if let Some(&l) = longs.iter().find(|&&l| l == name) {
        return Ok(if l == "help" { "help" } else { "version" });
    }
    let matches: Vec<&&str> = longs.iter().filter(|l| l.starts_with(name)).collect();
    match matches.len() {
        1 => Ok(if *matches[0] == "help" {
            "help"
        } else {
            "version"
        }),
        0 => Err(format!("Unknown option: {}", name)),
        _ => Err(format!(
            "ambiguous option: {} could match {}",
            name,
            matches
                .iter()
                .map(|m| format!("--{}", m))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Getopt::Long pass: permutes @ARGV, extracts --help/--version,
/// dies on unknown options or arguments to flag options.
/// Returns (opt_help, opt_version, remaining positional args).
fn getopt(args: &[String], prog: &str) -> Result<(bool, bool, Vec<String>), i32> {
    let mut help = false;
    let mut ver = false;
    let mut rest: Vec<String> = Vec::new();
    let mut end_opts = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if end_opts {
            rest.push(a.clone());
            i += 1;
            continue;
        }
        if a == "--" {
            end_opts = true;
            i += 1;
            continue;
        }
        let is_long = a.starts_with("--") && a.len() > 2;
        let is_single_dash_name = a.starts_with('-') && !a.starts_with("--") && a.len() > 1;
        if is_long || is_single_dash_name {
            // Split off =value like Getopt::Long.
            let body = if is_long { &a[2..] } else { &a[1..] };
            let (name, val) = match body.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (body, None),
            };
            // "-" alone and non-dash args are positional.
            match resolve_long(name) {
                Ok(canon) => {
                    if val.is_some() {
                        return Err(die_getopt(
                            prog,
                            &format!("Option {} does not take an argument", canon),
                        ));
                    }
                    match canon {
                        "help" => help = true,
                        _ => ver = true,
                    }
                    i += 1;
                    continue;
                }
                Err(e) => {
                    // For single-dash getopt_compat names, Getopt reports
                    // the bare name; same for long.
                    return Err(die_getopt(prog, &e));
                }
            }
        }
        rest.push(a.clone());
        i += 1;
    }
    Ok((help, ver, rest))
}

/// Perl truthiness: undef, "", and "0" are false.
fn ptrue(s: &Option<Vec<u8>>) -> bool {
    match s {
        Some(v) => !v.is_empty() && v.as_slice() != b"0",
        None => false,
    }
}

/// check_env_utf8: env var must be non-empty; Perl's decode_utf8 is
/// lenient (CHECK=0) so malformed input is accepted, never warned.
fn env_utf8(var: &str, _prog: &str) -> Option<String> {
    let raw = env::var_os(var)?;
    let bytes = os_bytes(&raw);
    if bytes.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(unix)]
fn os_bytes(s: &OsString) -> &[u8] {
    use std::os::unix::ffi::OsStrExt;
    s.as_os_str().as_bytes()
}
#[cfg(not(unix))]
fn os_bytes(s: &OsString) -> &[u8] {
    s.to_str().unwrap_or("").as_bytes()
}

fn os_bytes_vec(bytes: &[u8]) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(bytes.to_vec())
    }
    #[cfg(not(unix))]
    {
        OsString::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// `/^(.*)\s+<(.*)>$/` on a decoded string.
fn split_name_email(s: &str) -> Option<(String, String)> {
    if !s.ends_with('>') {
        return None;
    }
    let body = &s[..s.len() - 1];
    // Rightmost '<' preceded by whitespace.
    for (p, _) in body.match_indices('<').rev() {
        let before = &body[..p];
        if let Some(last_ch) = before.chars().last() {
            if last_ch.is_whitespace() {
                // Greedy (.*) leaves \s+ as the single char before '<'.
                let name = before[..before.len() - last_ch.len_utf8()].to_string();
                let email = body[p + 1..].to_string();
                return Some((name, email));
            }
        }
    }
    None
}

/// getpwuid gecos fallback for fullname. /etc/passwd is parsed as
/// bytes so an invalid-UTF-8 gecos still reaches the decode check.
fn gecos_fullname(prog: &str) -> String {
    // Perl $< = real uid.
    let uid_out = Command::new("id")
        .arg("-ru")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let passwd = match fs::read("/etc/passwd") {
        Ok(p) => p,
        Err(_) => return String::new(),
    };
    for line in passwd.split(|&b| b == b'\n') {
        let fields: Vec<&[u8]> = line.split(|&b| b == b':').collect();
        if fields.len() < 7 || fields[2] != uid_out.as_bytes() {
            continue;
        }
        let gecos = fields[4];
        if gecos.is_empty() {
            return String::new();
        }
        return match std::str::from_utf8(gecos) {
            Ok(g) => g.split(',').next().unwrap_or("").to_string(),
            Err(_) => {
                let _ = writeln!(
                    io::stderr(),
                    "{} warning: passwd full name field for uid {}\nis not UTF-8 encoded; ignoring",
                    prog,
                    uid_out
                );
                String::new()
            }
        };
    }
    String::new()
}

/// Perl `use open ':utf8'` read-layer warning: at most one warning
/// per line, naming the byte at the first malformed position.
/// Patch bytes themselves pass through unchanged (Perl downgrades
/// Latin-1-range results back to bytes for system()).
fn utf8_warn_line(line: &[u8], prog: &str, lineno: usize, caller: usize) {
    let Err(e) = std::str::from_utf8(line) else {
        return;
    };
    let bad = line[e.valid_up_to()];
    let _ = writeln!(
        io::stderr(),
        "utf8 \"\\x{:02X}\" does not map to Unicode at {} line {}, <PATCH> line {}.",
        bad,
        prog,
        caller,
        lineno
    );
}

/// Byte length of a Perl-\s char at position i (ASCII ws or a
/// validly-encoded Unicode whitespace char).
fn perl_space_len(bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes[i];
    if matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        return Some(1);
    }
    // Try decoding one UTF-8 char here.
    for len in 2..=4 {
        if i + len <= bytes.len() {
            if let Ok(s) = std::str::from_utf8(&bytes[i..i + len]) {
                if let Some(c) = s.chars().next() {
                    if c.is_whitespace() {
                        return Some(len);
                    }
                }
            }
        }
    }
    None
}

/// Length of the leading \s+ run (0 if none).
fn leading_ws_len_b(bytes: &[u8]) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        match perl_space_len(bytes, i) {
            Some(l) => i += l,
            None => break,
        }
    }
    i
}

fn ascii_lower(b: u8) -> u8 {
    if b.is_ascii_uppercase() {
        b + 32
    } else {
        b
    }
}

fn starts_with_ci(bytes: &[u8], prefix: &str) -> bool {
    bytes.len() >= prefix.len()
        && bytes[..prefix.len()]
            .iter()
            .zip(prefix.bytes())
            .all(|(&b, p)| ascii_lower(b) == p)
}

/// `^bug-debian:\s+https?://bugs.debian.org/N` (case-insensitive,
/// unanchored end). Returns captured digit bytes.
fn match_bug_debian(line: &[u8]) -> Option<Vec<u8>> {
    let rest = line.strip_prefix(b"bug-debian:").or_else(|| {
        // case-insensitive prefix
        if starts_with_ci(line, "bug-debian:") {
            Some(&line["bug-debian:".len()..])
        } else {
            None
        }
    })?;
    let ws = leading_ws_len_b(rest);
    if ws == 0 {
        return None;
    }
    let after = &rest[ws..];
    for scheme in [b"https://".as_slice(), b"http://".as_slice()] {
        if let Some(stripped) = after.strip_prefix(scheme) {
            let stripped = stripped.strip_prefix(b"bugs.debian.org/")?;
            let digits: Vec<u8> = stripped
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .copied()
                .collect();
            return (!digits.is_empty()).then_some(digits);
        }
    }
    None
}

/// `^bug-ubuntu:\s+https://.*launchpad.net/.*/N` (case-insensitive).
fn match_bug_ubuntu(line: &[u8]) -> Option<Vec<u8>> {
    let rest = if starts_with_ci(line, "bug-ubuntu:") {
        &line["bug-ubuntu:".len()..]
    } else {
        return None;
    };
    let ws = leading_ws_len_b(rest);
    if ws == 0 {
        return None;
    }
    let lower_rest = &rest[ws..];
    // https:// is matched case-insensitively in Perl; compare lowered.
    let lowered: Vec<u8> = lower_rest.iter().map(|&b| ascii_lower(b)).collect();
    let scheme = b"https://";
    if !lowered.starts_with(scheme) {
        return None;
    }
    let after_scheme = &lower_rest[scheme.len()..];
    // .*launchpad.net/ greedy → LAST occurrence (ci compare).
    let lp = b"launchpad.net/";
    let mut lp_pos = None;
    for i in 0..=after_scheme.len().saturating_sub(lp.len()) {
        if after_scheme[i..i + lp.len()]
            .iter()
            .zip(lp.iter())
            .all(|(&a, &p)| ascii_lower(a) == p)
        {
            lp_pos = Some(i);
        }
    }
    let lp_pos = lp_pos?;
    let tail = &after_scheme[lp_pos + lp.len()..];
    // .*\/([0-9]+) — rightmost '/' followed by ≥1 digit.
    for idx in (0..tail.len()).rev() {
        if tail[idx] == b'/' {
            let digits: Vec<u8> = tail[idx + 1..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .copied()
                .collect();
            if !digits.is_empty() {
                return Some(digits);
            }
        }
    }
    None
}

/// `^(Name):\s+(.*)` — value keeps trailing whitespace verbatim.
/// Returns raw bytes after the \s+ run.
fn field_value_b<'a>(line: &'a [u8], names: &[&[u8]]) -> Option<&'a [u8]> {
    for name in names {
        let prefix_len = name.len() + 1; // name + ':'
        if line.len() < prefix_len || line[name.len()] != b':' {
            continue;
        }
        if &line[..name.len()] != *name {
            continue;
        }
        let rest = &line[prefix_len..];
        let ws = leading_ws_len_b(rest);
        if ws == 0 {
            return None;
        }
        return Some(&rest[ws..]);
    }
    None
}

/// True when the value ends with a high-byte run that is not valid
/// UTF-8 — Perl's utf8-flagged string then truncates at exec time,
/// dropping everything appended after the description.
fn malformed_tail(bytes: &[u8]) -> bool {
    let start = bytes
        .iter()
        .rposition(|&b| b < 0x80)
        .map(|i| i + 1)
        .unwrap_or(0);
    let tail = &bytes[start..];
    !tail.is_empty() && std::str::from_utf8(tail).is_err()
}

struct PatchInfo {
    description: Option<Vec<u8>>,
    author: Option<Vec<u8>>,
    origin: Option<Vec<u8>>,
    debbug: Option<Vec<u8>>,
    lpbug: Option<Vec<u8>>,
}

/// Parse one patch file's DEP3 header.
fn parse_patch(path: &str, prog: &str) -> Option<PatchInfo> {
    // Perl open() fails on directories → silent skip.
    if Path::new(path).is_dir() {
        return None;
    }
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return None,
    };
    let mut info = PatchInfo {
        description: None,
        author: None,
        origin: None,
        debbug: None,
        lpbug: None,
    };
    let mut shebang = false;
    let mut dpatch = false;
    let mut lineno = 0usize;
    // Split on \n like Perl <$PATCH>; drop the phantom trailing segment.
    let mut raw_lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    if bytes.last() == Some(&b'\n') {
        raw_lines.pop();
    }
    // Perl reports the utf8 warning at the caller line of whichever
    // regex first scans the line: 142 for lines reaching the field
    // chain, otherwise the stale cop — 142 right after a field-chain
    // line, 126 otherwise (and always for line 1).
    let mut prev_reached = false;
    for raw in raw_lines {
        lineno += 1;
        let mut line: &[u8] = raw;
        let first_line = !shebang;
        if first_line {
            shebang = true;
            if line.starts_with(b"#!") {
                dpatch = true;
                shebang = true;
                utf8_warn_line(raw, prog, lineno, 126);
                continue;
            }
        }
        if line.starts_with(b"---") {
            utf8_warn_line(raw, prog, lineno, if prev_reached { 142 } else { 126 });
            break;
        }
        // chomp already done (split on \n; a trailing \r stays).
        let mut stripped = false;
        if dpatch {
            if let Some(s) = line.strip_prefix(b"# ") {
                line = s;
                stripped = true;
            }
        }
        let reached = !line.starts_with(b" ");
        // In dpatch mode an unstripped line that still reaches the
        // field chain reports at the readline caller (126), matching
        // the failed s/^# // path; stripped lines report 142.
        let caller = if lineno == 1 {
            126
        } else if reached {
            if dpatch && !stripped {
                126
            } else {
                142
            }
        } else if prev_reached {
            142
        } else {
            126
        };
        utf8_warn_line(raw, prog, lineno, caller);
        if !reached {
            prev_reached = false;
            continue;
        }
        prev_reached = true;
        // Field regexes — case-sensitive prefixes, unanchored end.
        if let Some(v) = field_value_b(line, &[b"Description", b"Subject"]) {
            info.description = Some(v.to_vec());
        } else if let Some(v) = field_value_b(line, &[b"Author", b"From"]) {
            info.author = Some(v.to_vec());
        } else if let Some(v) = field_value_b(line, &[b"Origin"]) {
            info.origin = Some(v.to_vec());
        } else if let Some(v) = match_bug_debian(line) {
            info.debbug = Some(v);
        } else if let Some(v) = match_bug_ubuntu(line) {
            info.lpbug = Some(v);
        }
    }
    Some(info)
}

/// Run dep3changelog; returns process exit code. `prog` is argv[0].
pub fn run(args: &[String], prog: &str) -> i32 {
    let prog_short = progname(prog);

    let (opt_help, opt_version, rest) = match getopt(args, &prog_short) {
        Ok(t) => t,
        Err(code) => return code,
    };
    if opt_help {
        print!("{}", usage(&prog_short));
        return 0;
    }
    if opt_version {
        print!("{}", version(&prog_short));
        return 0;
    }

    // check_env_utf8 for the four vars.
    let mut envmap: HashMap<String, String> = HashMap::new();
    for var in ["DEBFULLNAME", "NAME", "DEBEMAIL", "EMAIL"] {
        if let Some(v) = env_utf8(var, &prog_short) {
            envmap.insert(var.to_string(), v);
        }
    }

    // DEBEMAIL "Name <email>" split.
    if let Some(debemail) = envmap.get("DEBEMAIL").cloned() {
        if let Some((name, email)) = split_name_email(&debemail) {
            envmap.entry("DEBFULLNAME".to_string()).or_insert(name);
            envmap.insert("DEBEMAIL".to_string(), email);
        }
    }
    // If either is missing, try EMAIL the same way.
    if !envmap.contains_key("DEBEMAIL") || !envmap.contains_key("DEBFULLNAME") {
        if let Some(email_raw) = envmap.get("EMAIL").cloned() {
            if let Some((name, email)) = split_name_email(&email_raw) {
                envmap.entry("DEBFULLNAME".to_string()).or_insert(name);
                envmap.insert("EMAIL".to_string(), email);
            }
        }
    }

    // fullname resolution.
    let fullname = if let Some(v) = envmap.get("DEBFULLNAME") {
        v.clone()
    } else if let Some(v) = envmap.get("NAME") {
        v.clone()
    } else {
        gecos_fullname(&prog_short)
    };

    // email resolution.
    let email = if let Some(v) = envmap.get("DEBEMAIL") {
        v.clone()
    } else {
        envmap.get("EMAIL").cloned().unwrap_or_default()
    };

    // Collect leading non-dash args as patches.
    let mut patches: Vec<String> = Vec::new();
    let mut idx = 0;
    while idx < rest.len() && !rest[idx].starts_with('-') {
        patches.push(rest[idx].clone());
        idx += 1;
    }
    let dch_args: Vec<String> = rest[idx..].to_vec();

    for patch in &patches {
        // Perl's utf8 warnings report $0 verbatim (full argv[0]).
        let Some(info) = parse_patch(patch, prog) else {
            continue;
        };
        if !ptrue(&info.description) || (!ptrue(&info.origin) && !ptrue(&info.author)) {
            let _ = writeln!(io::stderr(), "{}: Invalid DEP3 header", patch);
            continue;
        }
        let description = info.description.as_deref().unwrap();
        // Perl quirk: when an interpolated field value ends with
        // malformed UTF-8, system() emits the changelog only up to the
        // end of that value's raw bytes — everything appended after
        // (including literal suffixes of the same append) is dropped.
        let mut changelog: Vec<u8> = Vec::new();
        let mut trunc_at: Option<usize> = None;
        changelog.extend_from_slice(patch.as_bytes());
        changelog.extend_from_slice(b": ");
        changelog.extend_from_slice(description);
        if malformed_tail(description) {
            trunc_at = Some(changelog.len());
        }
        if !changelog.ends_with(b".") {
            changelog.push(b'.');
        }
        if ptrue(&info.author) {
            let author = info.author.as_deref().unwrap();
            let fullname_email = format!("{} <{}>", fullname, email);
            if author != fullname.as_bytes() && author != fullname_email.as_bytes() {
                changelog.extend_from_slice(b"  Thanks to ");
                changelog.extend_from_slice(author);
                if malformed_tail(author) {
                    trunc_at = Some(changelog.len());
                }
                changelog.push(b'.');
            }
        }
        if ptrue(&info.debbug) || ptrue(&info.lpbug) {
            changelog.extend_from_slice(b"  Closes");
            if ptrue(&info.debbug) {
                changelog.extend_from_slice(b": #");
                changelog.extend_from_slice(info.debbug.as_deref().unwrap());
                if malformed_tail(info.debbug.as_deref().unwrap()) {
                    trunc_at = Some(changelog.len());
                }
            }
            if ptrue(&info.debbug) && ptrue(&info.lpbug) {
                changelog.push(b',');
            }
            if ptrue(&info.lpbug) {
                changelog.extend_from_slice(b" LP: #");
                changelog.extend_from_slice(info.lpbug.as_deref().unwrap());
                if malformed_tail(info.lpbug.as_deref().unwrap()) {
                    trunc_at = Some(changelog.len());
                }
            }
            changelog.push(b'.');
        }
        if let Some(n) = trunc_at {
            changelog.truncate(n);
        }
        // system('dch', $changelog, @ARGV) — status ignored.
        let _ = Command::new("dch")
            .arg(os_bytes_vec(&changelog))
            .args(&dch_args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status();
    }
    0
}
