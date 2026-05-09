use std::path::Path;

fn main() {
    let name = "archive.r00";
    let ext = Path::new(name).extension().and_then(|s| s.to_str()).unwrap();
    let is_rar_split = ext.len() >= 3 && ext.starts_with('r') && ext[1..].chars().all(|c| c.is_ascii_digit());
    println!("Is rar split: {}", is_rar_split);
}
