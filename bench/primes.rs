fn prime(n: i64) -> i64 {
    if n < 2 { return 0 }
    let mut d = 2;
    while d * d <= n { if n % d == 0 { return 0 } d += 1 }
    1
}
fn main() {
    let mut c = 0;
    for i in 1..=std::hint::black_box(1500000) { c += prime(i) }
    println!("{}", c);
}
