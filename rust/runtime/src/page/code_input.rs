use super::{Page, Surface};
use crate::{
    access::AccessHost,
    controls::{
        Point,
        code_entry::{CodeCells, CodeEntry, CodeKey, code_key},
        hit::HitWalk,
        input_keys::navigation,
        secret,
        typing::{Outcome, Report, Typed},
    },
    display::DecimalCharacters,
    layout::{drafts::DraftField, page::TextHost, tree::Kind},
    model::Frame,
    session::{Event, Input},
    values::{Error, Result},
};

const ON_TAP: u16 = 35;
const ON_CHANGE: u16 = 36;
const BINDING: u16 = 37;
const TAB: u16 = 48;

pub struct CodeState {
    pub cells: Vec<Option<u8>>,
    pub focused: Option<usize>,
    pub shaken: Option<(usize, f64)>,
}

impl Page<'_> {
    fn hosted_code(&mut self, id: crate::identity::InstanceId) -> Option<(u32, u32)> {
        self.layout.ensure_by_identity();
        let element = self.layout.live(id)?;
        let instance = self.layout.instance_of(element);
        (self.host_holds_focus() && self.is_code(instance)).then_some((instance, element))
    }

    pub fn code_state(&mut self, id: crate::identity::InstanceId) -> Result<Option<CodeState>> {
        let Some((instance, element)) = self.hosted_code(id) else { return Ok(None) };
        let is_focused = self.focus() == Some(instance);
        let entry = if is_focused {
            self.layout.typed_code(&self.session, instance)?
        } else {
            crate::access::code_entry(&self.session, &self.layout, instance, element)?
        };
        let focused = entry.focused.filter(|_| is_focused);
        Ok(Some(CodeState { cells: entry.cells().to_vec(), focused, shaken: self.layout.signs.shaken_cell(element) }))
    }

    pub fn forget_code(&mut self, id: crate::identity::InstanceId) -> bool {
        let is_code = self.hosted_code(id).is_some();
        if is_code {
            self.layout.forget_code(id);
        }
        is_code
    }

    pub fn take_code_cells(&mut self, id: crate::identity::InstanceId, cells: &[Option<u8>]) -> Result<()> {
        self.layout.ensure_by_identity();
        let Some(element) = self.layout.live(id) else { return Ok(()) };
        let instance = self.layout.instance_of(element);
        if !self.is_code(instance) || crate::access::is_secret(&self.session, instance)?
            || crate::controls::field_capture::protected_ancestor(&self.session, instance as usize)
        {
            return Ok(());
        }
        let mut entry = self.layout.typed_code(&self.session, instance)?;
        if entry.cells().len() != cells.len() || !entry.cells().iter().flatten().eq(cells.iter().flatten()) {
            return Ok(());
        }
        if entry.cells() != cells {
            for (i, &digit) in cells.iter().enumerate() {
                entry.set(digit, i);
            }
            self.layout.keep_code(&self.session, instance, &entry);
            self.framed_at = None;
            self.show_rows_again();
        }
        Ok(())
    }

    pub fn code_caret(&mut self, offset: Option<usize>) -> Option<(usize, Frame)> {
        let instance = self.focus().filter(|&instance| self.is_code(instance))?;
        let entry = self.layout.typed_code(&self.session, instance).ok()?;
        let caret = offset.unwrap_or(entry.caret());
        let frame = self.control_frame(instance).ok()?;
        let cell = CodeCells::new(frame, entry.cells().len() as u8).frames().nth(entry.cell(caret))?;
        Some((caret, cell))
    }

    fn is_bound(&self, instance: u32) -> bool {
        let props = self.session.instances().get(instance as usize).and_then(|node| node.properties.slice(self.session.properties()));
        props.is_some_and(|props| props.iter().any(|p| p.key == BINDING && p.binding.is_some()))
    }

    pub fn secret_name(&self, at: usize) -> Option<String> {
        let node = self.session.instances().get(at)?;
        if !matches!(Kind::from_code(node.kind), Some(Kind::TextField | Kind::SearchField | Kind::TokenField | Kind::CodeField)) {
            return None;
        }
        let props = node.properties.slice(self.session.properties())?;
        DraftField::secret_name(self.session.values(), props).map(|name| name.into_owned())
    }

    fn secret_field(&self, name: &str) -> Option<(u32, u32)> {
        self.session.instances().iter().enumerate().find_map(|(at, node)| {
            if self.secret_name(at)? != name { return None; }
            let element = self.layout.live(node.identity)?;
            (!self.layout.is_left_out(element, true)).then_some((at as u32, element))
        })
    }

    pub fn secret_text(&self, name: &str) -> Option<String> {
        let (instance, _) = self.secret_field(name)?;
        self.layout.content(&self.session, instance).ok().map(|content| content.0)
    }

    pub fn write_secret_text(&mut self, name: &str, text: &str) -> Result<bool> {
        let Some((instance, element)) = self.secret_field(name) else { return Ok(false) };
        if self.is_bound(instance) {
            return Ok(false);
        }
        if self.layout.content(&self.session, instance)?.0 == text {
            return Ok(true);
        }
        if self.is_code(instance) {
            let mut entry = self.layout.typed_code(&self.session, instance)?;
            entry.show(&DecimalCharacters, text).map_err(|_| Error::InvalidReference)?;
            entry.focused = Some(entry.resting_focus());
            self.layout.keep_code(&self.session, instance, &entry);
            self.keep_code_draft(instance, &entry.code())?;
        } else {
            self.layout.keep_draft(&self.session, instance, text)?;
        }
        self.layout.layout.tree.invalidate_from(element);
        self.framed_at = None;
        self.show_rows_again();
        Ok(true)
    }

    fn keep_code_draft(&mut self, instance: u32, code: &str) -> Result<()> {
        self.layout.keep_draft(&self.session, instance, code)?;
        let identity = self.session.instances()[instance as usize].identity;
        if let Some(typed) = self.layout.codes.iter_mut().find(|typed| typed.identity == identity) {
            typed.is_draft = true;
        }
        Ok(())
    }

    pub(super) fn is_code(&self, instance: u32) -> bool {
        self.session.instances().get(instance as usize).is_some_and(|node| node.kind == Kind::CodeField as u8)
    }

    pub(super) fn code_cell(&mut self, instance: u32, point: Point) -> Result<Option<usize>> {
        let count = self.layout.element(instance as usize).map_or(1, |e| self.layout.layout.tree.style(e).columns.max(1));
        let scene = self.interaction.as_mut().and_then(|state| state.view.scene()).ok_or(Error::PageFault)?;
        let node = scene.tree.nodes.get(instance as usize).ok_or(Error::InvalidReference)?;
        let frame = Frame { x: 0., y: 0., ..node.frame };
        let point = HitWalk::default().point_inside(&scene.tree, scene.root, instance, point);
        Ok(point.and_then(|point| CodeCells::new(frame, count).index(point)))
    }

    pub(super) fn pick_cell(
        &mut self,
        instance: u32,
        cell: usize,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<Outcome<'static>> {
        let mut entry = self.layout.typed_code(&self.session, instance)?;
        entry.focused = Some(cell);
        self.show_code(instance, &entry, surface, host)?;
        Ok(Outcome { handled: true, ..Outcome::default() })
    }

    pub(super) fn type_code(
        &mut self,
        mut instance: u32,
        input: Typed<'_>,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<Outcome<'static>> {
        let targets = self.interaction.as_ref().ok_or(Error::PageFault)?.view.targets();
        let control = targets.get(instance as usize).ok_or(Error::InvalidReference)?.control;
        let is_open = !control.disabled && !control.busy;
        let host_holds = self.host_holds_focus();
        let mut entry = self.layout.typed_code(&self.session, instance)?;
        let mut outcome = Outcome { handled: true, ..Outcome::default() };
        let digits = |text| CodeEntry::sanitized(&DecimalCharacters, text, usize::MAX).map_err(|_| Error::InvalidReference);
        match input {
            Typed::Key { code, letter, flags } => {
                let name = if code == TAB { Some("tab") } else { navigation(code).or(letter) };
                match code_key(name, flags, control.disabled, control.busy) {
                    CodeKey::Delete => {
                        let cell = entry.focused.unwrap_or_default();
                        let deletes = entry.set(None, cell);
                        entry.focused = Some(cell.saturating_sub(1));
                        if deletes {
                            self.tell_code(instance, &entry, "delete", surface, host, &mut outcome)?;
                        } else {
                            self.show_code(instance, &entry, surface, host)?;
                        }
                    }
                    CodeKey::Move(right) => {
                        let Some((next, submits)) = entry.move_focus(right) else { return Ok(outcome) };
                        entry.focused = Some(next);
                        self.show_code(instance, &entry, surface, host)?;
                        if submits && (is_open || host_holds) {
                            self.submit_code(instance, entry, surface, host, &mut outcome)?;
                        }
                    }
                    CodeKey::Submit => self.submit_code(instance, entry, surface, host, &mut outcome)?,
                    CodeKey::Refuse => self.refuse_code(instance, &entry, surface, host, &mut outcome)?,
                    CodeKey::Close => {
                        self.move_focus(None, surface, host)?;
                        outcome.left = true;
                    }
                    CodeKey::Leave | CodeKey::Ignore => outcome.handled = false,
                }
            }
            Typed::Text(text) | Typed::Replace { text, marked: None, .. } if is_open && !text.is_empty() => {
                let digits = digits(text)?;
                if digits.is_empty() {
                    self.refuse_code(instance, &entry, surface, host, &mut outcome)?;
                }
                for digit in digits.bytes() {
                    let Some(cell) = entry.focused else { break };
                    entry.set(Some(digit - b'0'), cell);
                    let (next, submits) = entry.advance(cell);
                    entry.focused = Some(next.unwrap_or(cell));
                    let told = self.tell_code(instance, &entry, "type", surface, host, &mut outcome)?;
                    if submits && host_holds {
                        outcome.reports.push((instance as usize, Report::Finished(entry.code())));
                        break;
                    }
                    let Some(at) = told else { break };
                    instance = at;
                    entry = self.layout.typed_code(&self.session, instance)?;
                    if submits {
                        self.submit_code(instance, entry, surface, host, &mut outcome)?;
                        break;
                    }
                    let target = self.interaction.as_ref().and_then(|state| state.view.targets().get(instance as usize));
                    if target.is_none_or(|t| t.control.disabled) {
                        break;
                    }
                }
            }
            Typed::Paste(text) if is_open => {
                let digits = digits(text)?;
                if apply_paste(&mut entry, &digits) {
                    let told = self.tell_code(instance, &entry, "paste", surface, host, &mut outcome)?;
                    if host_holds {
                        outcome.reports.push((instance as usize, Report::Finished(digits)));
                    } else if let Some(instance) = told {
                        let entry = self.layout.typed_code(&self.session, instance)?;
                        self.submit_code(instance, entry, surface, host, &mut outcome)?;
                    }
                }
            }
            Typed::Select([cell, _]) if host_holds && cell < entry.cells().len() => {
                entry.focused = Some(cell);
                self.show_code(instance, &entry, surface, host)?;
            }
            Typed::Focus(..) => {}
            _ => outcome.handled = false,
        }
        Ok(outcome)
    }

    fn show_code(
        &mut self,
        instance: u32,
        entry: &CodeEntry,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<()> {
        self.layout.keep_code(&self.session, instance, entry);
        let captured = self.interaction.as_ref().map(|state| state.controls.capture_instances(self.session.instances()));
        self.present_with_field(surface, host, false, None, captured)
    }

    fn refuse_code(
        &mut self,
        instance: u32,
        entry: &CodeEntry,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
        outcome: &mut Outcome<'_>,
    ) -> Result<()> {
        outcome.refused = true;
        if let Some((element, cell)) = self.layout.element(instance as usize).zip(entry.focused) {
            self.layout.signs.shake_cell(element, cell);
        }
        self.show_code(instance, entry, surface, host)
    }

    pub(super) fn has_empty_cell(&mut self, instance: u32) -> Result<bool> {
        Ok(self.is_code(instance) && self.layout.typed_code(&self.session, instance)?.first_empty().is_some())
    }

    pub(super) fn shake_empty_cell(
        &mut self,
        instance: u32,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<()> {
        let mut entry = self.layout.typed_code(&self.session, instance)?;
        entry.focused = entry.first_empty();
        self.refuse_code(instance, &entry, surface, host, &mut Outcome::default())
    }

    fn submit_code(
        &mut self,
        instance: u32,
        mut entry: CodeEntry,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
        outcome: &mut Outcome<'_>,
    ) -> Result<()> {
        if let Some(cell) = entry.first_empty() {
            entry.focused = Some(cell);
            if let Some(element) = self.layout.element(instance as usize) {
                self.layout.signs.shake_cell(element, cell);
            }
            return self.show_code(instance, &entry, surface, host);
        }
        let code = entry.code();
        if self.host_holds_focus() {
            outcome.reports.push((instance as usize, Report::Finished(code)));
            return Ok(());
        }
        let secret = self.secret_name(instance as usize);
        let sent = if secret.is_some() { Input::Null } else { Input::Text(&code) };
        outcome.reports.push((instance as usize, Report::Submit(code.clone())));
        let identity = self.session.instances()[instance as usize].identity;
        let stayed = self.run_field(instance, &[(ON_TAP, sent)], None, surface, host)?;
        self.rebind_code_reports(stayed.then_some(instance), identity, secret, outcome);
        Ok(())
    }

    fn rebind_code_reports(
        &self,
        current: Option<u32>,
        identity: crate::identity::InstanceId,
        secret: Option<String>,
        outcome: &mut Outcome<'_>,
    ) -> Option<u32> {
        let at = current.or_else(|| self.layout.mounted_instance(identity));
        let Some(at) = at.filter(|&at| self.secret_name(at as usize) == secret) else {
            outcome.reports.clear();
            return None;
        };
        for (index, _) in &mut outcome.reports { *index = at as usize; }
        Some(at)
    }

    fn tell_code(
        &mut self,
        instance: u32,
        entry: &CodeEntry,
        kind: &'static str,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
        outcome: &mut Outcome<'_>,
    ) -> Result<Option<u32>> {
        self.layout.keep_code(&self.session, instance, entry);
        let identity = self.session.instances()[instance as usize].identity;
        let code = entry.code();
        let secret = self.secret_name(instance as usize);
        if !self.host_holds_focus() && self.layout.names_draft(&self.session, instance)? || secret.is_some() && !self.is_bound(instance) {
            self.keep_code_draft(instance, &code)?;
        }
        outcome.reports.push((instance as usize, Report::Code(code.clone(), kind)));
        let mut told = [("code", Input::Text(&code)), ("kind", Input::Text(kind))];
        if secret.is_some() {
            told = secret::Report::new(&code, kind).fields();
        }
        let stayed = self.run_field(instance, &[(ON_CHANGE, Input::Record(&told))], Some(&code), surface, host)?;
        let current = self.rebind_code_reports(stayed.then_some(instance), identity, secret, outcome);
        let Some(at) = current.filter(|&at| self.focus() == Some(at)) else { return Ok(None) };
        let target = self.interaction.as_ref().and_then(|state| state.view.targets().get(at as usize));
        Ok(target.filter(|t| !t.control.busy).map(|_| at))
    }

    pub fn write_host_field(&mut self, identity: crate::identity::InstanceId, text: &str, surface: Surface, host: &mut (impl TextHost + AccessHost)) -> Result<bool> {
        let Some(at) = self.layout.mounted_instance(identity) else { return Ok(false) };
        let item = self.session.instances().get(at as usize).ok_or(Error::InvalidReference)?;
        let kind = Kind::from_code(item.kind);
        if !matches!(kind, Some(Kind::TextField | Kind::SearchField | Kind::TokenField)) || !self.tab_visible(at) {
            return Ok(false);
        }
        self.session.step(&[])?;
        let draft;
        let text = if kind == Some(Kind::SearchField) && !crate::access::is_secret(&self.session, at)? {
            use crate::controls::{field::clean, search::query};
            draft = clean(text, false);
            let next = query(&draft);
            let changed = query(&self.layout.content(&self.session, at)?.0) != next;
            self.layout.keep_draft(&self.session, at, &draft)?;
            if let Some(e) = self.layout.element(at as usize) {
                self.layout.layout.tree.invalidate_from(e);
            }
            if !changed {
                self.run_field(at, &[], None, surface, host)?;
                return Ok(true);
            }
            next
        } else { text };
        self.run_field(at, &[(ON_CHANGE, Input::Text(text))], Some(text), surface, host)?;
        Ok(true)
    }

    pub(super) fn run_field(
        &mut self,
        instance: u32,
        actions: &[(u16, Input<'_>)],
        text: Option<&str>,
        surface: Surface,
        host: &mut (impl TextHost + AccessHost),
    ) -> Result<bool> {
        let captured = self.interaction.as_mut().ok_or(Error::PageFault)?.controls.capture(&mut self.session);
        let node = self.session.instances().get(instance as usize).ok_or(Error::InvalidReference)?;
        let props = node.properties.slice(self.session.properties()).ok_or(Error::InvalidReference)?;
        let identity = node.identity;
        let binding = props.iter().find(|p| p.key == BINDING).and_then(|p| p.binding);
        let set = binding.zip(text).map(|(slot, text)| Event::Set(slot, Input::Text(text)));
        let acts = |property| props.iter().any(|p| p.key == property && p.action.is_some());
        let actions = actions.iter().filter(|action| acts(action.0));
        let actions = actions.map(|(property, value)| Event::ActivateWith { instance, property: *property, arguments: std::slice::from_ref(value) });
        let events: Vec<_> = set.into_iter().chain(actions).collect();
        if !events.is_empty() {
            self.session.step_with_more(&mut self.layout, &events)?;
        }
        self.present_with_field(surface, host, false, None, Some(captured))?;
        self.leave_unseen_focus(host)?;
        Ok(self.session.instances().get(instance as usize).is_some_and(|node| node.identity == identity))
    }
}

fn apply_paste(entry: &mut CodeEntry, digits: &str) -> bool {
    if digits.is_empty() || digits.len() != entry.cells().len() {
        return false;
    }
    for (cell, digit) in digits.bytes().enumerate() {
        entry.set(Some(digit - b'0'), cell);
    }
    entry.focused = Some(digits.len() - 1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_ignores_empty_code_entry_without_underflow() {
        let mut entry = CodeEntry::default();
        assert!(!apply_paste(&mut entry, ""));
        assert!(entry.cells().is_empty());
        assert_eq!(entry.focused, None);
    }

    #[test]
    fn paste_fills_matching_cells_and_ignores_mismatch() {
        let mut entry = CodeEntry::default();
        entry.resize(3).unwrap();
        assert!(!apply_paste(&mut entry, ""));
        assert!(!apply_paste(&mut entry, "70"));
        assert_eq!(entry.code(), "");
        assert!(apply_paste(&mut entry, "708"));
        assert_eq!(entry.cells(), [Some(7), Some(0), Some(8)]);
        assert_eq!(entry.focused, Some(2));
    }
}
