use super::*;

fn clean(value: &str, multiline: bool) -> String {
    value.chars().filter(|character| !character.is_control()
        || multiline && matches!(character, '\n' | '\t')).collect()
}

fn disabled(reason: &mut Option<String>) {
    if let Some(reason) = reason {
        *reason = clean(reason, true);
        if reason.is_empty() { *reason = "Unavailable in the native owner".into(); }
    }
}

fn retain_control(control: &mut Control) -> bool {
    if !identifier(&control.id) || !identifier(&control.revision) { return false; }
    control.title = clean(&control.title, false);
    if control.title.is_empty() { control.title = control.id.clone(); }
    control.description = clean(&control.description, true);
    control.aliases.retain(|name| alias(name));
    disabled(&mut control.disabled);
    match &mut control.input {
        Input::Choice { options, current, default } => {
            let mut counts = BTreeMap::new();
            for option in options.iter() { *counts.entry(option.value.clone()).or_insert(0usize) += 1; }
            options.retain_mut(|option| {
                if !identifier(&option.value) || counts.get(&option.value) != Some(&1) { return false; }
                option.title = clean(&option.title, false);
                if option.title.is_empty() { option.title = option.value.clone(); }
                option.description = clean(&option.description, true);
                disabled(&mut option.disabled);
                true
            });
            for value in [current, default] { if value.as_ref().is_some_and(|value| !identifier(value)) { *value = None; } }
        },
        Input::Group { controls } => {
            let mut seen = BTreeSet::new();
            controls.retain(|id| identifier(id) && seen.insert(id.clone()));
        },
        Input::Info { text: body } => *body = clean(body, true),
        Input::Action | Input::Text { .. } => {},
    }
    control.validate().is_ok()
}

impl Catalog {
    pub fn retain_usable(&mut self) -> Result<bool, String> {
        let before = self.clone();
        self.summary = clean(&self.summary, false);
        self.notices = self.notices.iter().map(|notice| clean(notice, true)).collect();
        let mut counts = BTreeMap::new();
        for control in &self.controls { *counts.entry(control.id.clone()).or_insert(0usize) += 1; }
        self.controls.retain_mut(|control| counts.get(&control.id) == Some(&1) && retain_control(control));
        let ids: BTreeSet<_> = self.controls.iter().map(|control| control.id.clone()).collect();
        for control in &mut self.controls {
            if let Input::Group { controls } = &mut control.input { controls.retain(|id| ids.contains(id)); }
        }
        let mut aliases = BTreeMap::new();
        for control in &self.controls { for name in &control.aliases { *aliases.entry(name.clone()).or_insert(0usize) += 1; } }
        for control in &mut self.controls { control.aliases.retain(|name| aliases.get(name) == Some(&1)); }
        let indices: BTreeMap<_, _> = self.controls.iter().enumerate().map(|(index, control)| (control.id.clone(), index)).collect();
        let mut seen = BTreeSet::new();
        let mut reachable = vec![false; self.controls.len()];
        self.roots.retain(|root| {
            let Some(index) = indices.get(root).copied() else { return false; };
            if !seen.insert(root.clone()) { return false; }
            let mut marks = vec![0; self.controls.len()];
            if visit(index, &self.controls, &indices, &mut marks).is_err() { return false; }
            for (index, mark) in marks.iter().enumerate() { reachable[index] |= *mark == 2; }
            true
        });
        let mut index = 0;
        self.controls.retain(|_| { let keep = reachable[index]; index += 1; keep });
        let changed = *self != before;
        if changed {
            self.notices.push("Some native control metadata is partial; independently observed controls remain available.".into());
        }
        self.validate()?;
        Ok(changed)
    }
}

