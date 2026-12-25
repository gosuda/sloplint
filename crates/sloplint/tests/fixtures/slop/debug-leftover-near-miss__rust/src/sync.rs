pub fn total(items: &[u32]) -> u32 {
    let sum = items.iter().sum();
    println!("total is {sum}");
    eprintln!("Debug mode is on");
    sum
}

pub fn log_debug(message: &str) {
    eprintln!("[DEBUG] {message}");
}

fn dbg(value: u32) -> u32 {
    value
}

pub fn double(value: u32) -> u32 {
    dbg(value) * 2
}
