use super::*;

impl Snapshot {
    pub(super) fn retain_available_observations(&mut self) -> Result<(), Failure> {
        if self.parts.activity.validate().is_err() {
            self.parts.activity = Part::default();
        }
        if self.parts.input.validate().is_err()
            || self.parts.input.value.as_ref().is_some_and(|value| value.observation.validate().is_err()) {
            self.parts.input = Part::default();
        } else if self.parts.input.status == PartStatus::Fresh
            && self.parts.input.value.as_ref().is_some_and(|value| value.frame.as_ref().is_some_and(|frame| !frame.settled)) {
            self.parts.input.status = PartStatus::Stale;
        }
        if self.parts.routes.validate().is_err() { self.parts.routes = Part::default(); }
        if self.parts.pending.validate().is_err() { self.parts.pending = Part::default(); }
        if let Some(pending) = &mut self.parts.pending.value {
            let before = pending.len();
            let mut counts = BTreeMap::new();
            for request in pending.iter() { *counts.entry(request.instance_id.clone()).or_insert(0usize) += 1; }
            pending.retain(|request| counts.get(&request.instance_id) == Some(&1) && request.validate().is_ok());
            if pending.len() != before { self.parts.pending.complete = false; }
        }
        if self.parts.catalog.validate().is_err() { self.parts.catalog = Part::default(); }
        if let Some(catalog) = &mut self.parts.catalog.value {
            if catalog.retain_usable().map_err(|reason| Failure::new(Code::UnsupportedShape, reason))? {
                self.parts.catalog.complete = false;
            }
        }
        let mut counts = BTreeMap::new();
        for descriptor in &self.parts.descriptors { *counts.entry(descriptor.control_id.clone()).or_insert(0usize) += 1; }
        let before = self.parts.descriptors.len();
        self.parts.descriptors.retain(|descriptor| counts.get(&descriptor.control_id) == Some(&1)
            && descriptor.capability.action == ActionId::Control
            && descriptor.capability.validate().is_ok()
            && self.parts.catalog.value.as_ref().is_some_and(|catalog| catalog.control(&descriptor.control_id).is_some()));
        if before != self.parts.descriptors.len() { self.parts.catalog.complete = false; }
        let actions: Vec<_> = self.parts.capabilities.iter().map(|capability| capability.action).collect();
        self.parts.capabilities.retain(|capability| capability.action != ActionId::Control
            && actions.iter().filter(|action| **action == capability.action).count() == 1 && capability.validate().is_ok());
        if validate_cursors(&self.parts.cursors).is_err() { self.parts.cursors.clear(); }
        Ok(())
    }
}
