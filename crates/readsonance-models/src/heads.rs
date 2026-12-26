use serde::Deserialize;

use crate::{ModelError, similarity};

/// The names and constants that belong to a file of weights.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    version: u32,
    heads: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    bias: f32,
}

/// Light classifiers on top of a model: each one turns a vector into one number.
#[derive(Clone, Debug)]
pub struct Heads<T> {
    version: u32,
    heads: Vec<(T, f32, Vec<f32>)>,
}

impl<T: Copy> Heads<T> {
    /// Reads the index and the weights, with one row of little-endian numbers per head.
    ///
    /// # Errors
    ///
    /// The files do not match, or `read_name` does not know a name.
    pub fn read(
        index: &str,
        weights: &[u8],
        read_name: impl Fn(&str) -> Option<T>,
    ) -> Result<Self, ModelError> {
        let index: Index =
            serde_json::from_str(index).map_err(|error| ModelError::Heads(error.to_string()))?;
        let (numbers, rest) = weights.as_chunks::<4>();
        let numbers: Vec<f32> = numbers
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        let width = numbers.len().checked_div(index.heads.len()).unwrap_or(0);
        if width == 0 || !rest.is_empty() || width * index.heads.len() != numbers.len() {
            return Err(ModelError::Heads("the weights have another size".into()));
        }
        let heads = index
            .heads
            .into_iter()
            .zip(numbers.chunks_exact(width))
            .map(|(entry, row)| {
                let name = read_name(&entry.name).ok_or(ModelError::Heads(entry.name))?;
                Ok((name, entry.bias, row.to_vec()))
            })
            .collect::<Result<_, ModelError>>()?;
        Ok(Self {
            version: index.version,
            heads,
        })
    }

    /// Version of the method. Results of different versions are not comparable.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The numbers that each vector must have.
    pub fn inputs(&self) -> usize {
        self.heads
            .first()
            .map_or(0, |(_, _, weights)| weights.len())
    }

    /// What each number of [`Heads::apply`] means.
    pub fn names(&self) -> impl ExactSizeIterator<Item = T> {
        self.heads.iter().map(|(name, _, _)| *name)
    }

    /// One number per head, in the order of [`Heads::names`].
    pub fn apply(&self, vector: &[f32]) -> Vec<f32> {
        self.heads
            .iter()
            .map(|(_, bias, weights)| similarity(weights, vector) + bias)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{"version":3,"heads":[{"name":"a","bias":1},{"name":"b","bias":0}]}"#;

    fn bytes(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn first_letter(name: &str) -> Option<char> {
        name.chars().next()
    }

    #[test]
    fn each_head_is_a_product_and_a_constant() {
        let heads = Heads::read(INDEX, &bytes(&[1.0, 2.0, 0.0, -1.0]), first_letter).unwrap();
        assert_eq!(heads.version(), 3);
        assert_eq!(heads.inputs(), 2);
        assert_eq!(heads.names().collect::<Vec<_>>(), ['a', 'b']);
        assert_eq!(heads.apply(&[1.0, 1.0]), [4.0, -1.0]);
    }

    #[test]
    fn files_that_do_not_match_are_refused() {
        assert!(Heads::read(INDEX, &bytes(&[1.0, 2.0, 3.0]), first_letter).is_err());
        assert!(Heads::read(INDEX, &[], first_letter).is_err());
        assert!(Heads::<char>::read(INDEX, &bytes(&[1.0, 2.0]), |_| None).is_err());
    }
}
