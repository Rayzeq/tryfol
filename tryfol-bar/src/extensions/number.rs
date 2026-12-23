pub trait FormatFixed {
	fn format_fixed(self, min_width: usize) -> String;
}

/// The digit count of the integral part, as the decimal part can have infintely many digits.
#[allow(
	clippy::cast_possible_truncation,
	clippy::cast_sign_loss,
	reason = "I know what I'm doing (hopefully)"
)]
fn digit_count(mut number: f64) -> u32 {
	number = number.abs();
	if number < 1.0 {
		return 1;
	}
	(number.log10()) as u32 + 1
}

impl FormatFixed for f64 {
	fn format_fixed(self, min_width: usize) -> String {
		let int_len = digit_count(self) as usize;
		let precision = min_width.saturating_sub(int_len + 1);
		format!("{self:min_width$.precision$}")
	}
}
