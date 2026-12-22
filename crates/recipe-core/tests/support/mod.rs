/// The random numbers that the Go tests and generators use too.
pub struct Sequence(pub u64);
impl Sequence {
    /// A number from 0 to n-1.
    pub fn next(&mut self, n: i64) -> i64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as i64
    }
}
