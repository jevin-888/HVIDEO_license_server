// 生成 bcrypt 哈希，用于 seed-admin（默认 123456）
// 运行: cargo run --example bcrypt_hash
fn main() {
    let password = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "123456".to_string());
    let h = bcrypt::hash(&password, bcrypt::DEFAULT_COST).unwrap();
    println!("{}", h);
}
