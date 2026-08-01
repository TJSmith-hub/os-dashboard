use std::fmt;

/// A provider failure. `Permanent` means stop polling this provider for the
/// rest of the session; `Transient` means retry with backoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    Permanent(String),
    Transient(String),
}

impl ProviderError {
    pub fn message(&self) -> &str {
        match self {
            ProviderError::Permanent(m) | ProviderError::Transient(m) => m,
        }
    }

    pub fn is_permanent(&self) -> bool {
        matches!(self, ProviderError::Permanent(_))
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for ProviderError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permanent_is_permanent_and_transient_is_not() {
        assert!(ProviderError::Permanent("no nvml".into()).is_permanent());
        assert!(!ProviderError::Transient("busy".into()).is_permanent());
    }

    #[test]
    fn message_is_readable_for_both_variants() {
        assert_eq!(ProviderError::Permanent("a".into()).message(), "a");
        assert_eq!(ProviderError::Transient("b".into()).message(), "b");
    }
}
