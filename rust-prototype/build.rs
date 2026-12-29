use std::{env,path::Path};
fn main(){
    println!("cargo:rustc-check-cfg=cfg(has_private_review)");
    println!("cargo:rerun-if-changed=private-review/fixture.rs");
    let root=env::var_os("CARGO_MANIFEST_DIR").expect("Missing package root");
    if env::var_os("CARGO_FEATURE_PRIVATE_FIXTURES").is_some() && Path::new(&root).join("private-review/fixture.rs").is_file(){println!("cargo:rustc-cfg=has_private_review");}
}
