use crate::model::{PropertyValue, SlotId};
use std::borrow::Cow;

pub(crate) enum Reads {
    One(SlotId),
    Other(Box<[SlotId]>),
}

impl Reads {
    fn new(slots: &[SlotId]) -> Self {
        match slots {
            &[slot] => Self::One(slot),
            slots => Self::Other(slots.into()),
        }
    }

    fn slots(&self) -> &[SlotId] {
        match self {
            Self::One(slot) => std::slice::from_ref(slot),
            Self::Other(slots) => slots,
        }
    }
}

pub(crate) struct Consumer {
    pub instance: u32,
    pub property: usize,
    pub source: PropertyValue,
    reads: Reads,
}

impl Clone for Reads {
    fn clone(&self) -> Self {
        Self::new(self.slots())
    }
}

impl Consumer {
    pub(crate) fn slots(&self) -> &[SlotId] {
        self.reads.slots()
    }

    pub(crate) fn reads_any(&self, slots: &[SlotId]) -> bool {
        self.reads.slots().iter().any(|slot| slots.contains(slot))
    }

    pub(crate) fn updated_reads(&self, reads: &mut Vec<SlotId>) -> Option<Reads> {
        reads.sort_unstable_by_key(|s| s.0);
        reads.dedup();
        (self.reads.slots() != reads.as_slice()).then(|| Reads::new(reads))
    }
}

#[derive(Default)]
pub(crate) struct Dependencies {
    consumers: Vec<Consumer>,
    rebuild: Vec<bool>,
    by_slot: Vec<Vec<usize>>,
}

impl Dependencies {
    pub(crate) fn len(&self) -> usize {
        self.consumers.len()
    }

    pub(crate) fn clear(&mut self) {
        self.consumers.clear();
        self.rebuild.clear();
        self.by_slot.iter_mut().for_each(Vec::clear);
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        self.consumers.capacity() * size_of::<Consumer>()
            + self.by_slot.capacity() * size_of::<Vec<usize>>()
            + self
                .by_slot
                .iter()
                .map(|c| c.capacity() * size_of::<usize>())
                .sum::<usize>()
    }

    pub(crate) fn within(&self, properties: std::ops::Range<usize>) -> &[Consumer] {
        let start = self.consumers.partition_point(|c| c.property < properties.start);
        let rest = &self.consumers[start..];
        &rest[..rest.partition_point(|c| c.property < properties.end)]
    }

    pub(crate) fn find(&self, property: usize) -> Option<usize> {
        let at = self.consumers.partition_point(|consumer| consumer.property < property);
        self.consumers.get(at).is_some_and(|consumer| consumer.property == property).then_some(at)
    }

    pub(crate) fn copy(&mut self, consumer: &Consumer, instance: u32, property: usize) {
        self.insert(instance, property, consumer.source, consumer.reads.clone());
    }

    pub(crate) fn copy_within(
        &mut self,
        properties: std::ops::Range<usize>,
        instance_shift: i64,
        property_shift: i64,
    ) {
        if properties.is_empty() || self.consumers.is_empty() {
            return;
        }
        let start = self.consumers.partition_point(|c| c.property < properties.start);
        let count = self.consumers[start..].partition_point(|c| c.property < properties.end);
        for index in start..start + count {
            let instance = (i64::from(self.consumers[index].instance) + instance_shift) as u32;
            let property = (self.consumers[index].property as i64 + property_shift) as usize;
            let source = self.consumers[index].source;
            let reads = self.consumers[index].reads.clone();
            self.insert(instance, property, source, reads);
        }
    }

    pub(crate) fn truncate(&mut self, count: usize) {
        self.consumers.truncate(count);
        for consumers in &mut self.by_slot {
            consumers.retain(|&consumer| consumer < count);
        }
    }

    pub(crate) fn follow(
        &mut self,
        untouched_prop: usize,
        mut to: impl FnMut(u32, usize) -> Option<(u32, usize)>,
    ) {
        if self.consumers.is_empty() {
            return;
        }
        let start = if untouched_prop > 0 {
            self.consumers.partition_point(|c| c.property < untouched_prop)
        } else {
            0
        };
        debug_assert!(self.consumers[..start].iter().all(|c| {
            to(c.instance, c.property) == Some((c.instance, c.property))
        }));
        let old_len = self.consumers.len();
        let mut prev = if start > 0 {
            self.consumers[start - 1].property
        } else {
            0
        };
        let mut sorted = true;
        let mut write = start;
        for read in start..old_len {
            let consumer = &self.consumers[read];
            if let Some((instance, property)) = to(consumer.instance, consumer.property) {
                if property < prev {
                    sorted = false;
                }
                prev = property;
                if write != read {
                    self.consumers.swap(write, read);
                }
                self.consumers[write].instance = instance;
                self.consumers[write].property = property;
                write += 1;
            }
        }
        self.consumers.truncate(write);
        if write == old_len && sorted {
            return;
        }
        if !sorted {
            self.consumers[start..].sort_by_key(|consumer| consumer.property);
            if start > 0
                && self
                    .consumers
                    .get(start)
                    .is_some_and(|c| c.property < self.consumers[start - 1].property)
            {
                self.consumers.sort_by_key(|consumer| consumer.property);
            }
        }
        self.index();
    }

    pub(crate) fn sort(&mut self) {
        self.consumers.sort_by_key(|consumer| consumer.property);
        self.index();
    }

    fn index(&mut self) {
        self.by_slot.iter_mut().for_each(Vec::clear);
        for (index, consumer) in self.consumers.iter().enumerate() {
            for slot in consumer.reads.slots() {
                let slot = slot.0 as usize;
                if self.by_slot.len() <= slot {
                    self.by_slot.resize_with(slot + 1, Vec::new);
                }
                self.by_slot[slot].push(index);
            }
        }
    }

    pub(crate) fn remap(&mut self, to: impl Fn(usize, u32, usize) -> Option<(u32, usize)>) {
        if self.consumers.is_empty() {
            return;
        }
        let mut prev = 0;
        let mut sorted = true;
        let mut at = 0usize;
        self.consumers.retain_mut(|consumer| {
            let index = at;
            at += 1;
            if let Some((instance, property)) = to(index, consumer.instance, consumer.property) {
                if property < prev {
                    sorted = false;
                }
                prev = property;
                consumer.instance = instance;
                consumer.property = property;
                true
            } else {
                false
            }
        });
        if !sorted {
            self.consumers.sort_by_key(|consumer| consumer.property);
        }
        self.by_slot.iter_mut().for_each(Vec::clear);
        for (index, consumer) in self.consumers.iter().enumerate() {
            for slot in consumer.reads.slots() {
                let slot = slot.0 as usize;
                if self.by_slot.len() <= slot {
                    self.by_slot.resize_with(slot + 1, Vec::new);
                }
                self.by_slot[slot].push(index);
            }
        }
    }

    pub(crate) fn require_rebuild(&mut self, reads: &[SlotId]) {
        for &slot in reads {
            let index = slot.0 as usize;
            if index >= self.rebuild.len() {
                self.rebuild.resize(index + 1, false);
            }
            self.rebuild[index] = true;
        }
    }

    pub(crate) fn rebuilds(&self, slot: SlotId) -> bool {
        self.rebuild.get(slot.0 as usize).copied().unwrap_or(false)
    }

    pub(crate) fn add(
        &mut self,
        instance: u32,
        property: usize,
        source: PropertyValue,
        reads: &mut Vec<SlotId>,
    ) {
        if reads.is_empty() {
            return;
        }
        reads.sort_unstable_by_key(|s| s.0);
        reads.dedup();
        self.insert(instance, property, source, Reads::new(reads));
    }

    fn insert(&mut self, instance: u32, property: usize, source: PropertyValue, reads: Reads) {
        let index = self.consumers.len();
        for &slot in reads.slots() {
            let slot = slot.0 as usize;
            if self.by_slot.len() <= slot {
                self.by_slot.resize_with(slot + 1, Vec::new);
            }
            self.by_slot[slot].push(index);
        }
        self.consumers.push(Consumer {
            instance,
            property,
            source,
            reads,
        });
    }
    pub(crate) fn affected_by(&self, slots: &[SlotId]) -> Cow<'_, [usize]> {
        let affected = |slot: &SlotId| {
            self.by_slot
                .get(slot.0 as usize)
                .map(Vec::as_slice)
                .unwrap_or_default()
        };
        if let [slot] = slots {
            return affected(slot).into();
        }
        let mut consumers: Vec<_> = slots.iter().flat_map(affected).copied().collect();
        consumers.sort_unstable();
        consumers.dedup();
        consumers.into()
    }
    pub(crate) fn consumer(&self, id: usize) -> &Consumer {
        &self.consumers[id]
    }
    pub(crate) fn replace(&mut self, id: usize, updated: Reads) {
        let old = self.consumers[id].reads.slots();
        let reads = updated.slots();
        for s in old.iter().filter(|s| !reads.contains(s)) {
            self.by_slot[s.0 as usize].retain(|&c| c != id);
        }
        for s in reads.iter().filter(|s| !old.contains(s)) {
            let s = s.0 as usize;
            if self.by_slot.len() <= s {
                self.by_slot.resize_with(s + 1, Vec::new);
            }
            self.by_slot[s].push(id);
        }
        self.consumers[id].reads = updated;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Value;
    use std::collections::BTreeSet;

    fn slots(values: &[u32]) -> Vec<SlotId> {
        values.iter().copied().map(SlotId).collect()
    }

    fn reading(values: &[u32]) -> Dependencies {
        let mut dependencies = Dependencies::default();
        dependencies.add(
            0,
            0,
            PropertyValue::Constant(Value::Null),
            &mut slots(values),
        );
        dependencies
    }

    fn assert_pair(left: &[u32], right: &[u32]) {
        let expected = left.iter().any(|slot| right.contains(slot));
        for (reads, changed) in [(left, right), (right, left)] {
            let dependencies = reading(reads);
            let changed = slots(changed);
            assert_eq!(
                !dependencies.affected_by(&changed).is_empty(),
                expected,
                "{left:?} {right:?}"
            );
            let consumers = &dependencies.consumers;
            assert_eq!(
                consumers.iter().any(|c| c.reads_any(&changed)),
                expected,
                "{left:?} {right:?}"
            );
        }
        let union: BTreeSet<u32> = left.iter().chain(right).copied().collect();
        let both = reading(&[left, right].concat());
        assert_eq!(both.len(), usize::from(!union.is_empty()));
        for consumer in &both.consumers {
            assert!(
                consumer
                    .slots()
                    .iter()
                    .map(|slot| slot.0)
                    .eq(union.iter().copied())
            );
            let mut backwards: Vec<_> = union.iter().rev().copied().map(SlotId).collect();
            assert!(consumer.updated_reads(&mut backwards).is_none());
        }
        for slot in union
            .iter()
            .copied()
            .chain([0, 63, 64, 65, 127, 128, 4095, 4096])
        {
            assert_eq!(
                !both.affected_by(&[SlotId(slot)]).is_empty(),
                union.contains(&slot)
            );
        }
    }

    #[test]
    fn sparse_slots_of_a_large_state_meet_only_themselves() {
        let groups: [&[u32]; 8] = [
            &[],
            &[0],
            &[63, 64],
            &[127],
            &[64, 190, 4095],
            &[2047, 3002],
            &[2048, 4094],
            &[63, 127, 4095],
        ];
        for left in groups {
            for right in groups {
                assert_pair(left, right);
            }
        }
        for (left, right) in [
            (&[64, 127][..], &[128, 191][..]),
            (&[128], &[64, 192]),
            (&[64, 192], &[192]),
            (&[192], &[64, 192, 4095]),
            (&[4095], &[4094]),
            (&[4095], &[64, 4095]),
            (&[], &[4095]),
            (&[64, 4095], &[2048]),
            (&[4095], &[64, 2048]),
            (&[64, 4095], &[3]),
            (&[300, 900], &[100]),
            (&[4095, 64, 130, 2048, 7, 2111], &[4095]),
            (&[4095], &[4031]),
            (&[64], &[128]),
        ] {
            assert_pair(left, right);
        }
    }

    #[test]
    fn random_slots_of_a_large_state_match_a_reference_set() {
        let mut state = 0x0510_75e7_u64;
        let mut next = || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let shapes = [
            (0, 64),
            (0, 201),
            (64, 64),
            (3000, 1096),
            (4032, 64),
            (0, 4096),
        ];
        let mut met = 0;
        for _ in 0..2000 {
            let mut random = || {
                let (start, count) = shapes[(next() % shapes.len() as u64) as usize];
                (0..next() % 5)
                    .map(|_| start + (next() % count) as u32)
                    .collect::<Vec<_>>()
            };
            let left = [random(), random()].concat();
            let right = random();
            assert_pair(&left, &right);
            met += usize::from(left.iter().any(|slot| right.contains(slot)));
            for _ in 0..left.len() + right.len() + redraws(&left, &right) {
                next();
            }
        }
        assert!(met > 0);
    }

    fn redraws(left: &[u32], right: &[u32]) -> usize {
        let union: BTreeSet<_> = left.iter().chain(right).collect();
        3 * union.len() - usize::from(!union.is_empty())
    }
}
