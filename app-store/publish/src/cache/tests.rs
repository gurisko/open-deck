use super::*;

const NAR: &str = "1w1fff338fvdw53sqgamddn1b2xgds473pv6y13gizdbqjv4i5p3.nar.xz";

fn narinfo_text(url: &str, sig: bool) -> String {
    let mut text = format!(
        "StorePath: /nix/store/vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk-bmc-widget-nameday\n\
         URL: {url}\n\
         Compression: xz\n\
         FileHash: sha256:1w1fff338fvdw53sqgamddn1b2xgds473pv6y13gizdbqjv4i5p3\n\
         FileSize: 100\n\
         NarHash: sha256:0c0v8y2kmk2g7z0mvfqbhszm4g7gw2iwmd0b0gq9jx7qx1rkbmn5\n\
         NarSize: 4096\n\
         References: \n"
    );
    if sig {
        text.push_str("Sig: app-store-cache-1:c2lnbmF0dXJl\n");
    }
    text
}

fn cache(narinfo: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("BUG: create a temporary directory");
    std::fs::write(
        dir.path().join(CACHE_INFO),
        "StoreDir: /nix/store\nWantMassQuery: 1\nPriority: 40\n",
    )
    .expect("BUG: write nix-cache-info");
    std::fs::create_dir(dir.path().join("nar")).expect("BUG: create nar/");
    std::fs::write(dir.path().join("nar").join(NAR), b"nar bytes").expect("BUG: write the NAR");
    std::fs::write(
        dir.path().join("vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk.narinfo"),
        narinfo,
    )
    .expect("BUG: write the narinfo");
    dir
}

#[test]
fn parses_the_fields_the_store_reads() {
    assert_eq!(
        Narinfo::parse(&narinfo_text(&format!("nar/{NAR}"), true)).expect("BUG: a valid narinfo"),
        Narinfo {
            store_path: "/nix/store/vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk-bmc-widget-nameday".to_owned(),
            url: format!("nar/{NAR}"),
            nar_size: 4096,
            references: Vec::new(),
            signatures: vec!["app-store-cache-1:c2lnbmF0dXJl".to_owned()],
        }
    );
}

#[test]
fn flattening_puts_the_nar_beside_its_narinfo() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), true));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    flatten(cache.path(), out.path()).expect("BUG: a signed cache flattens");
    assert_eq!(
        std::fs::read(out.path().join(NAR)).expect("BUG: the NAR is in the flat folder"),
        b"nar bytes"
    );
}

#[test]
fn flattening_rewrites_only_the_url_line() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), true));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    flatten(cache.path(), out.path()).expect("BUG: a signed cache flattens");
    assert_eq!(
        std::fs::read_to_string(out.path().join("vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk.narinfo"))
            .expect("BUG: the narinfo is in the flat folder"),
        narinfo_text(NAR, true)
    );
}

#[test]
fn flattening_carries_nix_cache_info() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), true));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    flatten(cache.path(), out.path()).expect("BUG: a signed cache flattens");
    assert!(out.path().join(CACHE_INFO).is_file());
}

#[test]
fn flattening_reports_each_narinfo_at_its_flat_url() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), true));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let narinfos = flatten(cache.path(), out.path()).expect("BUG: a signed cache flattens");
    assert_eq!(
        narinfos.iter().map(|n| n.url.as_str()).collect::<Vec<_>>(),
        vec![NAR]
    );
}

#[test]
fn flattening_takes_an_unsigned_narinfo_for_signing_later() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), false));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let narinfos = flatten(cache.path(), out.path()).expect("BUG: an unsigned cache flattens");
    assert!(narinfos[0].signatures.is_empty());
}

#[test]
fn the_flat_cache_reads_back_as_flattened() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), true));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let flattened = flatten(cache.path(), out.path()).expect("BUG: a valid cache flattens");
    assert_eq!(
        read_flat(out.path()).expect("BUG: the flat cache reads"),
        flattened
    );
}

#[test]
fn a_narinfo_signed_by_the_cache_key_passes() {
    let narinfo = Narinfo::parse(&narinfo_text(NAR, true)).expect("BUG: a valid narinfo");
    assert!(check_signed(&[narinfo], "app-store-cache-1").is_ok());
}

#[test]
fn an_unsigned_narinfo_fails_the_signature_check() {
    let narinfo = Narinfo::parse(&narinfo_text(NAR, false)).expect("BUG: a valid narinfo");
    assert!(check_signed(&[narinfo], "app-store-cache-1").is_err());
}

#[test]
fn a_narinfo_signed_by_another_key_fails_the_signature_check() {
    let narinfo = Narinfo::parse(&narinfo_text(NAR, true)).expect("BUG: a valid narinfo");
    assert!(check_signed(&[narinfo], "app-store-cache-2").is_err());
}

#[test]
fn flattening_refuses_a_url_outside_nar() {
    let cache = cache(&narinfo_text(&format!("nar/../{NAR}"), true));
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let err = flatten(cache.path(), out.path()).expect_err("BUG: a URL leaving nar/ is refused");
    assert!(err.to_string().contains("unexpected URL"), "got: {err:#}");
}

#[test]
fn flattening_keeps_a_nar_two_narinfos_share() {
    let cache = cache(&narinfo_text(&format!("nar/{NAR}"), true));
    let twin = narinfo_text(&format!("nar/{NAR}"), true).replace(
        "vl0w6qr3n4yl50jj9xzhr2xzqxnzixrk-bmc-widget-nameday",
        "h0000000000000000000000000000000-bmc-widget-twin",
    );
    std::fs::write(
        cache
            .path()
            .join("h0000000000000000000000000000000.narinfo"),
        twin,
    )
    .expect("BUG: write the twin narinfo");
    let out = tempfile::tempdir().expect("BUG: create a temporary directory");
    let narinfos = flatten(cache.path(), out.path()).expect("BUG: a shared NAR flattens");
    assert_eq!(narinfos.len(), 2);
}

#[test]
fn references_are_read_as_base_names() {
    let text =
        narinfo_text(NAR, false).replace("References: \n", "References: aaaa-glibc bbbb-bash\n");
    assert_eq!(
        Narinfo::parse(&text)
            .expect("BUG: a valid narinfo")
            .references,
        vec!["aaaa-glibc", "bbbb-bash"]
    );
}
