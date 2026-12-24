//! How rare each word stem is across the documents of a store (hooks/lib/stem-rarity.mjs).

use std::collections::HashMap;

pub struct StemRarity {
    df: HashMap<String, usize>,
    sets: usize,
    rare_max_df: usize,
    top: f64,
}

impl StemRarity {
    /// Each item of `stem_sets` is one document's stems, without repeats.
    pub fn new<'a, S: IntoIterator<Item = &'a String>>(stem_sets: impl IntoIterator<Item = S>, share: f64, min_df: usize) -> StemRarity {
        let mut df: HashMap<String, usize> = HashMap::new();
        let mut sets = 0;
        for set in stem_sets {
            sets += 1;
            for stem in set {
                *df.entry(stem.clone()).or_insert(0) += 1;
            }
        }
        let rare_max_df = min_df.max((sets as f64 * share).floor() as usize);
        StemRarity { df, sets, rare_max_df, top: (1.0 + sets as f64).ln() }
    }

    /// 1 for a stem in one set, near 0 for one in all.
    pub fn weight(&self, stem: &str) -> f64 {
        let df = self.df.get(stem).copied().unwrap_or(1);
        (1.0 + self.sets as f64 / df as f64).ln() / self.top
    }

    pub fn is_rare(&self, stem: &str) -> bool {
        self.df.get(stem).copied().unwrap_or(0) <= self.rare_max_df
    }
}
