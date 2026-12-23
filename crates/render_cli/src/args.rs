use std::path::PathBuf;
use std::str::FromStr;

/// `--name value` or `--name=value` pairs, checked against the names a command knows.
pub struct Args(Vec<(String, String)>);

impl Args {
    pub fn parse(mut raw: impl Iterator<Item = String>, known: &[&str]) -> Result<Self, String> {
        let mut out: Vec<(String, String)> = vec![];
        while let Some(a) = raw.next() {
            let Some(a) = a.strip_prefix("--") else {
                return Err(format!("unexpected argument \"{a}\""));
            };
            let (name, value) = match a.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (a.to_string(), None),
            };
            if !known.contains(&&*name) {
                return Err(format!("unknown option --{name}; this command accepts --{}", known.join(", --")));
            }
            if out.iter().any(|o| o.0 == name) {
                return Err(format!("--{name} was given twice"));
            }
            let value = value.or_else(|| raw.next()).ok_or(format!("--{name} needs a value"))?;
            out.push((name, value));
        }
        Ok(Self(out))
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|o| o.0 == name).map(|o| &*o.1)
    }
    pub fn need(&self, name: &str) -> Result<&str, String> {
        self.get(name).ok_or(format!("--{name} is required"))
    }
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        self.get(name).map(PathBuf::from)
    }
    /// A number within `lo..=hi`, or `None` when the option is absent.
    pub fn number<T: FromStr + PartialOrd + std::fmt::Display>(
        &self,
        name: &str,
        lo: T,
        hi: T,
    ) -> Result<Option<T>, String> {
        let Some(s) = self.get(name) else { return Ok(None) };
        match s.parse::<T>() {
            Ok(v) if v >= lo && v <= hi => Ok(Some(v)),
            _ => Err(format!("--{name} must be a number from {lo} to {hi}, not \"{s}\"")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Args, String> {
        Args::parse(s.split_whitespace().map(String::from), &["seed", "json"])
    }

    #[test]
    fn options_are_checked() {
        let a = parse("--seed 7 --json=out=1.json").unwrap();
        assert_eq!((a.number("seed", 0u64, 9), a.get("json")), (Ok(Some(7)), Some("out=1.json")));
        assert_eq!(a.number("other", 0, 1), Ok(None));
        assert!(a.number("seed", 0u64, 5).unwrap_err().contains("from 0 to 5"));
        assert!(a.number("json", 0u64, 5).is_err());
        assert!(a.need("tail").is_err());
        for bad in ["seed", "--sed 1", "--seed", "--seed 1 --seed 2"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
