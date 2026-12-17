#[inline(never)]
fn work(n: i64) -> i64 {
    let mut s = 0;
    for i in 1..=n { for j in 1..=1000 { s += i * j % 7; } }
    s
}
fn main() { println!("{}", work(std::hint::black_box(30000))); }
