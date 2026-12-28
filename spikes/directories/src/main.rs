use directories::{ProjectDirs, UserDirs};

fn main() {
    println!("== UserDirs ==");
    if let Some(d) = UserDirs::new() {
        println!("home_dir     = {:?}", d.home_dir());
        println!("desktop_dir  = {:?}", d.desktop_dir());
        println!("document_dir = {:?}", d.document_dir());
        println!("download_dir = {:?}", d.download_dir());
    }
    println!("\n== ProjectDirs (qualifier='', org='', app='RustyHarness') ==");
    if let Some(p) = ProjectDirs::from("", "", "RustyHarness") {
        println!("config_dir = {:?}", p.config_dir());
        println!("data_dir   = {:?}", p.data_dir());
        println!("cache_dir  = {:?}", p.cache_dir());
        println!("preference_dir = {:?}", p.preference_dir());
    }
    println!("\n== ProjectDirs (qualifier='com.rustyharness', org='', app='RustyHarness') ==");
    if let Some(p) = ProjectDirs::from("com.rustyharness", "", "RustyHarness") {
        println!("config_dir = {:?}", p.config_dir());
        println!("data_dir   = {:?}", p.data_dir());
    }
    println!("\n== ProjectDirs (qualifier='', org='RustyHarness', app='RustyHarness') ==");
    if let Some(p) = ProjectDirs::from("", "RustyHarness", "RustyHarness") {
        println!("config_dir = {:?}", p.config_dir());
        println!("data_dir   = {:?}", p.data_dir());
    }
}
