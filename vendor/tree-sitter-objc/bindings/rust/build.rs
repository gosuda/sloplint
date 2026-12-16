use std::{env, fs::File, io, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let src_dir = std::path::Path::new("src");

    let mut c_config = cc::Build::new();
    c_config.std("c11").include(src_dir);

    #[cfg(target_env = "msvc")]
    c_config.flag("-utf-8");

    let archive = File::open(src_dir.join("parser.c.zst"))?;
    let mut parser = ruzstd::decoding::StreamingDecoder::new(archive)?;
    let path =
        PathBuf::from(env::var_os("OUT_DIR").ok_or("Cargo did not set OUT_DIR")?).join("parser.c");
    let mut output = File::create(&path)?;
    io::copy(&mut parser, &mut output)?;
    drop(output);
    c_config.file(path);
    println!("cargo:rerun-if-changed=src/parser.c.zst");

    let scanner_path = src_dir.join("scanner.c");
    c_config.file(scanner_path);
    println!("cargo:rerun-if-changed=src/scanner.c");

    c_config.compile("tree-sitter-objc");
    Ok(())
}
