/// Adds with the lost digits carried along (Neumaier), as Python's `sum` does.
///
/// Choices between equally good fingerings hang on the last digit, and the Python version is what this one is checked against.
pub fn sum(values: impl IntoIterator<Item = f64>) -> f64 {
    let (mut total, mut lost) = (0.0_f64, 0.0_f64);
    for value in values {
        let next = total + value;
        lost += if total.abs() >= value.abs() {
            (total - next) + value
        } else {
            (value - next) + total
        };
        total = next;
    }
    total + lost
}
