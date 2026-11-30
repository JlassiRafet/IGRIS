//! A key held in memory for the one call that needs it (decision 0013): masked in `Debug`, never
//! in an argument list (the argv types that take it are `'static`), a file or a log, and
//! overwritten when it is cleared or dropped.

pub struct Secret(String);

impl Secret {
    pub fn new(s: String) -> Secret {
        Secret(s)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The key itself, for the one place that writes it to a child's stdin.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Overwrite the bytes where they are (no copy); volatile writes cannot be optimised away.
    pub fn clear(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        for b in &mut bytes {
            // SAFETY: `b` is a valid, aligned, exclusive reference to one byte.
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        std::hint::black_box(&bytes);
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_is_masked_and_clear_empties_the_key() {
        let mut s = Secret::new("sk-test-123".into());
        assert_eq!(format!("{s:?}"), "Secret(***)");
        assert_eq!(s.expose(), "sk-test-123");
        s.clear();
        assert!(s.is_empty() && s.expose().is_empty());
    }
}
