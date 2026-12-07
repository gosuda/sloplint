fn main() {
    let src_dir = std::path::Path::new("src");
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let mut c_config = cc::Build::new();
    c_config.std("c11").include(src_dir);

    #[cfg(target_env = "msvc")]
    c_config.flag("-utf-8");

    // The generated parser exceeds GitHub's 100MB blob limit, and a gzip copy
    // exceeds the crates.io 10MB crate limit, so the committed artifact is
    // parser.c.zst (`zstd -19 --long=27`). A fresh regen produces
    // src/parser.c (gitignored); builds decompress the packed copy into
    // OUT_DIR when the plain file is absent.
    let parser_path = src_dir.join("parser.c");
    let parser_zst = src_dir.join("parser.c.zst");
    let parser_path = if parser_path.exists() {
        parser_path
    } else {
        let packed = std::fs::File::open(&parser_zst)
            .expect("src/parser.c.zst missing: regenerate the vendored grammar");
        let mut dec = ruzstd::decoding::StreamingDecoder::new(packed).unwrap();
        let out = out_dir.join("parser.c");
        let mut f = std::fs::File::create(&out).unwrap();
        std::io::copy(&mut dec, &mut f).unwrap();
        out
    };
    c_config.file(&parser_path);
    println!("cargo:rerun-if-changed={}", parser_path.to_str().unwrap());
    println!("cargo:rerun-if-changed={}", parser_zst.to_str().unwrap());

    let scanner_path = src_dir.join("scanner.c");
    c_config.file(&scanner_path);
    println!("cargo:rerun-if-changed={}", scanner_path.to_str().unwrap());

    c_config.compile("tree-sitter-cpp");
}
