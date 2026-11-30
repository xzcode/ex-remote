//! Developer-side offline inspection; never executes or installs a package.
fn main(){
    let mut args=std::env::args_os().skip(1);
    let Some(path)=args.next()else{
        eprintln!("Usage: cargo run -p remote-ex-desktop-features --example verify-release -- <absolute-package-path>");
        std::process::exit(2);
    };
    if args.next().is_some(){eprintln!("Select exactly one package");std::process::exit(2);}
    match remote_ex_desktop_features::release_evidence::inspect(
        std::path::Path::new(&path),std::env::consts::OS,std::env::consts::ARCH
    ){
        Ok(report)=>{
            println!("{}",serde_json::to_string_pretty(&report).expect("fixed report serializes"));
            if !report.package_matches{std::process::exit(1);}
        }
        Err(e)=>{eprintln!("Verification unavailable: {e}");std::process::exit(1);}
    }
}
