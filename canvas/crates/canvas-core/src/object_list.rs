use crate::Object;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

/// A published document owns a contiguous paint list. An edit shares that
/// prefix until it needs to modify an existing object or a plugin requests the
/// whole slice. A rejected edit drops only its private suffix.
#[derive(Clone, Debug, Default)]
pub(super) struct ObjectList {
    base: Arc<Vec<Object>>,
    appended: Option<Vec<Object>>,
    contiguous: OnceLock<Arc<Vec<Object>>>,
    available: OnceLock<bool>,
}

impl ObjectList {
    pub fn begin(&mut self) {
        debug_assert!(self.appended.is_none());
        self.appended = Some(Vec::new());
    }

    pub fn len(&self) -> usize {
        self.base.len() + self.appended.as_ref().map_or(0, Vec::len)
    }

    pub fn push(&mut self, object: Object) {
        self.contiguous.take();
        if let Some(tail) = &mut self.appended {
            tail.push(object);
        } else {
            if object.geometry_unavailable {
                self.available = OnceLock::from(false);
            }
            Arc::make_mut(&mut self.base).push(object);
        }
    }

    pub fn finish(&mut self) {
        if let Some(tail) = self.appended.take().filter(|tail| !tail.is_empty()) {
            if tail.iter().any(|o| o.geometry_unavailable) {
                self.available = OnceLock::from(false);
            }
            if let Some(joined) = self.contiguous.take() {
                self.base = joined;
            } else {
                Arc::make_mut(&mut self.base).extend(tail);
            }
        }
    }

    pub fn make_mut(&mut self) -> &mut Vec<Object> {
        self.finish();
        self.available.take();
        Arc::make_mut(&mut self.base)
    }

    pub fn into_vec(mut self) -> Vec<Object> {
        self.finish();
        Arc::unwrap_or_clone(self.base)
    }

    pub fn suffix(&self, start: usize) -> &[Object] {
        if let Some(tail) = &self.appended {
            if start >= self.base.len() {
                return &tail[start - self.base.len()..];
            }
        }
        &self[start..]
    }

    pub fn same(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.base, &b.base) && a.len() == a.base.len() && b.len() == b.base.len()
    }

    pub fn shares_prefix(&self, prior: &Self) -> bool {
        Arc::ptr_eq(&self.base, &prior.base) && prior.len() == prior.base.len()
    }

    pub fn base_available(&self) -> bool {
        *self
            .available
            .get_or_init(|| self.base.iter().all(|o| !o.geometry_unavailable))
    }

    pub fn position(&self, id: u64) -> Option<usize> {
        // IDs usually follow paint order. Imported or reordered paint lists need
        // the exact fallback. A freshly created object is normally in the tail.
        if let Some(i) = self
            .appended
            .as_ref()
            .and_then(|tail| tail.iter().position(|o| o.id == id))
        {
            return Some(self.base.len() + i);
        }
        self.base
            .binary_search_by_key(&id, |o| o.id)
            .ok()
            .or_else(|| self.base.iter().position(|o| o.id == id))
    }

    pub fn at(&self, i: usize) -> &Object {
        if i < self.base.len() {
            &self.base[i]
        } else {
            &self.appended.as_ref().unwrap()[i - self.base.len()]
        }
    }
}

impl Deref for ObjectList {
    type Target = [Object];
    fn deref(&self) -> &[Object] {
        match &self.appended {
            Some(tail) if !tail.is_empty() => self.contiguous.get_or_init(|| {
                let mut all = Vec::with_capacity(self.len());
                all.extend_from_slice(&self.base);
                all.extend_from_slice(tail);
                Arc::new(all)
            }),
            _ => &self.base,
        }
    }
}

impl From<Vec<Object>> for ObjectList {
    fn from(objects: Vec<Object>) -> Self {
        Self {
            base: Arc::new(objects),
            ..Self::default()
        }
    }
}

impl PartialEq for ObjectList {
    fn eq(&self, other: &Self) -> bool {
        Self::same(self, other) || self[..] == other[..]
    }
}

impl<'de> Deserialize<'de> for ObjectList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<Object>::deserialize(deserializer).map(Self::from)
    }
}

impl Serialize for ObjectList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self[..].serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, Result};
    use serde_json::Value;

    #[test]
    fn staged_append_preserves_readers_and_invalidates_the_fast_path_on_prefix_edit() -> Result<()>
    {
        let mut published = Document::default();
        let original = published.insert(0, "test.marker", 1, Value::Null)?;
        let reader = published.clone();
        let mut draft = published.clone();
        draft.objects.begin();
        let second = draft.insert(0, "test.marker", 1, Value::Null)?;
        assert_eq!(draft.object(second).unwrap().id, second);
        assert!(draft.objects.contiguous.get().is_none());
        assert_eq!(published.independent_append_start(&draft), Some(1));
        assert_eq!(reader.objects().len(), 1);
        assert_eq!(draft.objects().len(), 2);
        let mut abandoned = draft.clone();
        abandoned.name_placement(original, "temporary")?;
        assert_eq!(published.independent_append_start(&abandoned), None);
        drop(abandoned);
        let third = draft.insert(0, "test.marker", 1, Value::Null)?;
        assert_eq!(draft.objects().last().unwrap().id, third);
        draft.objects.finish();
        assert_eq!(draft.objects().len(), 3);
        assert_eq!(reader.objects()[0].display_name, None);
        assert_eq!(reader.objects().len(), 1);
        Ok(())
    }
}
