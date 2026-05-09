fn main() {
    let pwd = Some("123".to_string());
    let mut zip: zip::ZipArchive<std::fs::File> = unimplemented!();
    let entry = match &pwd {
        Some(p) => zip.by_index_decrypt(0, p.as_bytes()).unwrap().unwrap(),
        None => zip.by_index(0).unwrap(),
    };
}
