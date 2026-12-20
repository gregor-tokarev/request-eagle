use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crate lives under <repo>/crates/request-eagle")
        .to_path_buf()
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn strip_comments(source: &str) -> Vec<(usize, String)> {
    let mut lines = Vec::new();
    let mut in_block_comment = false;

    for (idx, raw_line) in source.lines().enumerate() {
        let mut out = String::new();
        let bytes = raw_line.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            if in_block_comment {
                if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    in_block_comment = false;
                    i += 2;
                } else {
                    i += 1;
                }
            } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                break;
            } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                in_block_comment = true;
                i += 2;
            } else {
                let ch = raw_line[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }

        lines.push((idx + 1, out));
    }

    lines
}

fn is_test_filename(name: &str) -> bool {
    name == "tests.rs" || name.ends_with("_tests.rs")
}

fn entry_file_impl_violations(path: &Path) -> Vec<String> {
    let source = fs::read_to_string(path).unwrap();
    let mut violations = Vec::new();
    let mut in_use_statement = false;

    for (line_no, code) in strip_comments(&source) {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }

        if in_use_statement {
            if trimmed.contains(';') {
                in_use_statement = false;
            }
            continue;
        }

        if trimmed.starts_with("use ")
            || trimmed.starts_with("pub use ")
            || trimmed.starts_with("pub(crate) use ")
            || trimmed.starts_with("pub(super) use ")
        {
            if !trimmed.contains(';') {
                in_use_statement = true;
            }
            continue;
        }

        if trimmed.starts_with("#[") || trimmed.starts_with("#![") {
            continue;
        }

        if let Some(rest) = strip_visibility_prefix(trimmed) {
            if rest.starts_with("mod ") {
                if rest.contains('{') {
                    violations.push(format!(
                        "{}:{line_no}: inline module body in entry file (put implementation/tests in child files)",
                        path.display()
                    ));
                }
                continue;
            }

            for keyword in [
                "fn ",
                "async fn ",
                "unsafe fn ",
                "const fn ",
                "struct ",
                "enum ",
                "trait ",
                "impl ",
                "impl<",
                "const ",
                "static ",
                "type ",
                "macro_rules!",
            ] {
                if rest.starts_with(keyword) {
                    violations.push(format!(
                        "{}:{line_no}: entry file defines `{}` instead of only module declarations and re-exports",
                        path.display(),
                        keyword.trim()
                    ));
                    break;
                }
            }
        }
    }

    violations
}

fn strip_visibility_prefix(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("pub(") {
        let close = rest.find(')')?;
        return Some(rest[close + 1..].trim_start());
    }
    if let Some(rest) = line.strip_prefix("pub ") {
        return Some(rest.trim_start());
    }
    Some(line)
}

fn count_non_test_mod_decls(path: &Path) -> usize {
    let source = fs::read_to_string(path).unwrap();
    let mut count = 0;
    let mut next_is_cfg_test = false;

    for (_, code) in strip_comments(&source) {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with("#[") {
            if trimmed.contains("cfg(test)") {
                next_is_cfg_test = true;
            }
            continue;
        }

        if let Some(rest) = strip_visibility_prefix(trimmed)
            && let Some(after_mod) = rest.strip_prefix("mod ")
        {
            let name = after_mod
                .trim_start()
                .trim_end_matches(';')
                .trim_end_matches('{')
                .trim();
            if !next_is_cfg_test && name != "tests" && !name.ends_with("_tests") {
                count += 1;
            }
        }

        next_is_cfg_test = false;
    }

    count
}

#[test]
fn no_gpui_ui_tests() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_rs_files(&root.join("crates"), &mut files);
    let self_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/repo_lints.rs");

    let mut violations = Vec::new();
    for file in files {
        if file == self_path {
            continue;
        }

        let source = fs::read_to_string(&file).unwrap();
        for (line_no, code) in strip_comments(&source) {
            if code.contains("gpui_kit::test") || code.contains("gpui::test") {
                violations.push(format!(
                    "{}:{line_no}: UI unit test attribute forbidden (`{}`)",
                    file.display(),
                    code.trim()
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "UI unit tests are forbidden; test headless logic with plain #[test]:\n{}",
        violations.join("\n")
    );
}

#[test]
fn module_layout_conventions() {
    let root = repo_root();
    let crates_dir = root.join("crates");
    let mut violations = Vec::new();

    for entry in fs::read_dir(&crates_dir).unwrap().flatten() {
        let src = entry.path().join("src");
        if !src.is_dir() {
            continue;
        }

        // 1. Forbid `mod.rs` anywhere in crate sources.
        let mut all_rs = Vec::new();
        collect_rs_files(&src, &mut all_rs);
        for file in &all_rs {
            if file.file_name().and_then(|n| n.to_str()) == Some("mod.rs") {
                violations.push(format!(
                    "{}: use a sibling `<name>.rs` entry file instead of `mod.rs`",
                    file.display()
                ));
            }
        }

        // 2. Multi-file crate `lib.rs` must be export-only and not wrap a single child module.
        let lib_rs = src.join("lib.rs");
        if lib_rs.is_file() {
            let sibling_rs: Vec<_> = fs::read_dir(&src)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|e| e.to_str()) == Some("rs")
                        && p.file_name().and_then(|n| n.to_str()) != Some("lib.rs")
                })
                .collect();

            if !sibling_rs.is_empty() {
                violations.extend(entry_file_impl_violations(&lib_rs));
                let non_test_mods = count_non_test_mod_decls(&lib_rs);
                if non_test_mods < 2 {
                    violations.push(format!(
                        "{}: crate root wraps only {non_test_mods} non-test child module; inline or flatten it",
                        lib_rs.display()
                    ));
                }
            }
        }

        // 3. Every module subdirectory with `.rs` files must pair with an export-only `<name>.rs`
        //    and contain at least 2 non-test implementation files.
        let mut dirs = Vec::new();
        collect_subdirs(&src, &mut dirs);
        for dir in dirs {
            let rs_children: Vec<String> = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                        p.file_name().and_then(|n| n.to_str()).map(str::to_owned)
                    } else {
                        None
                    }
                })
                .collect();

            if rs_children.is_empty() {
                continue;
            }

            let non_test_count = rs_children
                .iter()
                .filter(|name| !is_test_filename(name))
                .count();
            if non_test_count < 2 {
                violations.push(format!(
                    "{}: module folder has only {non_test_count} non-test .rs file(s); keep single-file modules beside siblings",
                    dir.display()
                ));
            }

            let entry_file = dir.with_extension("rs");
            if !entry_file.is_file() {
                violations.push(format!(
                    "{}: missing sibling entry file {}",
                    dir.display(),
                    entry_file.display()
                ));
            } else {
                violations.extend(entry_file_impl_violations(&entry_file));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Module layout violations:\n{}",
        violations.join("\n")
    );
}

fn collect_subdirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.push(path.clone());
            collect_subdirs(&path, out);
        }
    }
}

#[test]
fn ui_design_geometry_lints() {
    let root = repo_root();
    let ui_crates = [
        "agent_panel",
        "collections_panel_ui",
        "request-eagle",
        "settings_ui",
        "tab_ui",
        "theme",
        "workspace",
    ];

    let forbidden_patterns = [
        // Hardcoded pixel spacing (use relative spacing helpers instead).
        ".p(px(",
        ".px(px(",
        ".py(px(",
        ".pt(px(",
        ".pb(px(",
        ".pl(px(",
        ".pr(px(",
        ".m(px(",
        ".mx(px(",
        ".my(px(",
        ".mt(px(",
        ".mb(px(",
        ".ml(px(",
        ".mr(px(",
        ".gap(px(",
        ".gap_x(px(",
        ".gap_y(px(",
        // Hardcoded radii (use `theme.radius_tokens().sm/md/lg` or `theme.radius_full()`).
        ".rounded(px(",
        ".rounded_sm(",
        ".rounded_md(",
        ".rounded_lg(",
        ".rounded_xl(",
        ".rounded_2xl(",
        ".rounded_3xl(",
        // Hardcoded pixel font sizes (use `text_xs`..`text_xl` scale).
        ".text_size(px(",
    ];

    let mut violations = Vec::new();
    for crate_name in ui_crates {
        let mut files = Vec::new();
        collect_rs_files(
            &root.join("crates").join(crate_name).join("src"),
            &mut files,
        );

        for file in files {
            if file
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_test_filename)
            {
                continue;
            }

            let source = fs::read_to_string(&file).unwrap();
            for (line_no, code) in strip_comments(&source) {
                for pattern in forbidden_patterns {
                    if code.contains(pattern) {
                        violations.push(format!(
                            "{}:{line_no}: forbidden hardcoded UI geometry `{pattern}`",
                            file.display()
                        ));
                    }
                }
            }
        }
    }

    // Every settings page shares its insets, width constraints, sections and rows through `layout`.
    let settings_pages = [
        "crates/settings_ui/src/general.rs",
        "crates/settings_ui/src/proxy.rs",
        "crates/settings_ui/src/certificates.rs",
        "crates/settings_ui/src/agents/page.rs",
        "crates/settings_ui/src/appearance/page.rs",
        "crates/settings_ui/src/keybindings/page.rs",
    ];
    for page in settings_pages {
        let source = fs::read_to_string(root.join(page)).unwrap();
        if !source.contains("crate::layout") {
            violations.push(format!(
                "{page}: settings page must share layout primitives via `crate::layout`"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "UI design geometry violations:\n{}",
        violations.join("\n")
    );
}

#[test]
fn request_crate_has_no_ui_dependencies() {
    let manifest = fs::read_to_string(repo_root().join("crates/request/Cargo.toml")).unwrap();
    let mut in_deps = false;
    let mut bad = Vec::new();

    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_deps = trimmed == "[dependencies]" || trimmed == "[dev-dependencies]";
            continue;
        }
        if !in_deps || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some((key, value)) = trimmed.split_once('=') {
            let dep = key.trim();
            let is_ui = dep == "gpui"
                || dep == "gpui-kit"
                || dep == "gpui-base"
                || dep == "gpui-component"
                || dep == "workspace"
                || dep == "theme"
                || dep.ends_with("_ui")
                || value.contains("gpui-kit");
            if is_ui {
                bad.push(trimmed.to_owned());
            }
        }
    }

    assert!(
        bad.is_empty(),
        "crates/request must not depend on GPUI application or UI crates:\n{}",
        bad.join("\n")
    );
}

#[test]
fn gpui_kit_fork_patches_share_one_revision() {
    let manifest = fs::read_to_string(repo_root().join("Cargo.toml")).unwrap();
    let mut in_patch = false;
    let mut revs = BTreeSet::new();
    let mut count = 0;

    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_patch = trimmed == "[patch.crates-io]";
            continue;
        }
        if !in_patch || trimmed.starts_with('#') || !trimmed.contains("gregor-tokarev/gpui-kit") {
            continue;
        }

        let rev = trimmed
            .split("rev = \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("gpui-kit patch must pin an explicit rev");
        revs.insert(rev.to_owned());
        count += 1;
    }

    assert!(
        count >= 1,
        "expected gpui-kit entries under [patch.crates-io]"
    );
    assert_eq!(
        revs.len(),
        1,
        "all gpui-kit fork patches must pin the same commit rev, found: {revs:?}"
    );
}

#[test]
fn update_manifests_match_release_workflow() {
    let root = repo_root();
    let package_rs = fs::read_to_string(root.join("crates/updater/src/package.rs")).unwrap();
    let release_yml = fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap();

    let mut manifests = BTreeSet::new();
    let mut rest = package_rs.as_str();
    while let Some(start) = rest.find("\"request-eagle-update") {
        let after = &rest[start + 1..];
        let end = after.find('"').expect("closing quote");
        manifests.insert(after[..end].to_owned());
        rest = &after[end + 1..];
    }

    assert!(
        manifests.len() >= 5,
        "expected platform update manifests in package.rs, found: {manifests:?}"
    );
    for manifest in manifests {
        assert!(
            release_yml.contains(&manifest),
            "updater expects `{manifest}` which is missing from .github/workflows/release.yml"
        );
    }
}

#[test]
fn product_tagline_and_theme_count_stay_in_sync() {
    let root = repo_root();
    let needle = "native, source-available API client for macOS, Windows and Linux:";

    let extract = |rel: &str| -> String {
        let content = fs::read_to_string(root.join(rel)).unwrap();
        let start = content
            .find(needle)
            .unwrap_or_else(|| panic!("{rel} is missing canonical product tagline"));
        let tail = &content[start..];
        let end = tail.find(['.', '<', '"', '\n']).unwrap_or(tail.len());
        tail[..end].to_owned()
    };

    let readme = extract("README.md");
    let llms = extract("landing/public/llms.txt");
    let landing = extract("landing/src/pages/index.astro");
    assert_eq!(
        readme, llms,
        "README.md and landing/public/llms.txt taglines diverged"
    );
    assert_eq!(
        readme, landing,
        "README.md and landing/src/pages/index.astro taglines diverged"
    );

    let theme_files = fs::read_dir(root.join("crates/theme/themes"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().and_then(|ext| ext.to_str()) == Some("json"))
        .count();
    assert_eq!(
        theme_files, 11,
        "update README/landing theme family count if themes changed"
    );
    let readme_full = fs::read_to_string(root.join("README.md")).unwrap();
    assert!(
        readme_full.contains("eleven theme families"),
        "README.md should match the {theme_files} bundled theme families"
    );
}

#[test]
fn vendored_typescript_assets_match_pinned_sha256() {
    let assets = repo_root().join("crates/script_intelligence/src/assets");
    let expected = [
        (
            "typescript-5.9.3.js.gz",
            "971137df07a2fca71e2aebf058b49f8b6a0f39b6fbe0df18a993a84098d8f709",
        ),
        (
            "libraries.json.gz",
            "6600aa2ba6db6e7fb0a5c163e7d42f5939886e23bacb1725cc425197af357d6c",
        ),
        (
            "LICENSE.txt",
            "a7d00bfd54525bc694b6e32f64c7ebcf5e6b7ae3657be5cc12767bce74654a47",
        ),
        (
            "ThirdPartyNoticeText.txt",
            "1af3c68039c57e539422da82a4faada506ce6d0ea6f90e0b699d02dbcdb7a90c",
        ),
    ];

    for (name, expected_hex) in expected {
        let bytes = fs::read(assets.join(name)).unwrap();
        assert_eq!(
            sha256_hex(&bytes),
            expected_hex,
            "vendored asset {name} checksum mismatch"
        );
    }
}

#[test]
fn test_module_conventions() {
    let crates = repo_root().join("crates");
    let mut files = Vec::new();
    collect_rs_files(&crates, &mut files);

    let mut violations = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&crates).unwrap();
        let mut comps = rel.components();
        let _crate_name = comps.next();
        if comps.next().and_then(|c| c.as_os_str().to_str()) != Some("src") {
            continue;
        }

        let source = fs::read_to_string(&path).unwrap();
        let line_count = source.lines().count();
        let mut saw_cfg_test = false;

        for (line_no, code) in strip_comments(&source) {
            let trimmed = code.trim();
            if trimmed.is_empty() {
                continue;
            }

            if trimmed.starts_with("#[path") && trimmed.contains('=') {
                violations.push(format!(
                    "{}:{line_no}: avoid `#[path = ...]` — declare sibling `*_tests.rs` modules in the parent module or `lib.rs`",
                    path.display()
                ));
            }

            if trimmed == "#[cfg(test)]" {
                saw_cfg_test = true;
                continue;
            }

            if saw_cfg_test {
                if let Some(rest) = strip_visibility_prefix(trimmed)
                    && rest.starts_with("mod ")
                    && rest.contains('{')
                    && line_count > 500
                {
                    violations.push(format!(
                        "{}:{line_no}: inline `#[cfg(test)] mod` in {line_count}-line file — put tests in a sibling `*_tests.rs` declared in the parent module",
                        path.display()
                    ));
                }
                if !trimmed.starts_with("#[") {
                    saw_cfg_test = false;
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Test module convention violations:\n{}",
        violations.join("\n")
    );
}

/// Minimal FIPS 180-4 SHA-256 so this test suite stays std-only.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).next_multiple_of(64));
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        for (slot, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }

    state.iter().map(|word| format!("{word:08x}")).collect()
}
