use crate::desktop_input::{Host, Screen, at};
use loom_runtime::{
    access::Told,
    controls::{
        batch::Input as Touch,
        input_keys::{System, code},
        typing::{Outcome, Press, Rows, Segmented, Typed},
    },
    identity::InstanceId,
    model::Frame,
    page::AccessAction,
};

fn letters(text: &str) -> Vec<usize> {
    text.char_indices().map(|(at, letter)| at + letter.len_utf8()).collect()
}

impl Screen {
    pub fn typed(&mut self, input: Typed<'_>) {
        self.outcome(input);
    }

    pub fn outcome<'a>(&mut self, input: Typed<'a>) -> Outcome<'a> {
        if !self.calls.is_empty() {
            self.settle();
        }
        let rules = Segmented { clusters: letters, words: letters };
        let outcome = self.page.type_into(input, &rules, &Rows::default(), System::Linux, self.surface, &mut Host).unwrap();
        self.hear();
        outcome
    }

    pub fn enter(&mut self, text: &str) {
        self.typed(Typed::Text(text));
    }

    pub fn write(&mut self, digits: &str) {
        for digit in digits.chars() {
            self.enter(digit.encode_utf8(&mut [0; 4]));
        }
        self.frame();
    }

    pub fn press_key(&mut self, name: &str) {
        let letter = (name.len() == 1).then_some(name);
        self.typed(Typed::Key { code: code(name).unwrap_or(0), letter, flags: 0 });
    }

    pub fn traverse(&mut self, forward: bool) {
        self.input(&[Touch::Traverse { forward }, Touch::RevealFocus]);
    }

    pub fn tap(&mut self, x: f64, y: f64) {
        self.down(x, y);
        if !self.page.declines_focus_at(at(x, y)).unwrap() {
            self.typed(Typed::Focus(None, Some(Press { point: at(x, y), clicks: 1, extends: false })));
        }
        self.up(x, y);
        self.frame();
    }

    pub fn edits(&mut self) -> bool {
        self.page.focused_identity().is_some()
    }

    pub fn spoken_rows(&mut self) -> Vec<Told> {
        let area = Frame { width: self.surface.viewport.width, height: self.surface.viewport.height, ..Frame::default() };
        self.page.told(&Host, area, &mut Host).unwrap().unwrap()
    }

    pub fn act_on(&mut self, control: InstanceId, action: AccessAction) -> bool {
        let area = Frame { width: self.surface.viewport.width, height: self.surface.viewport.height, ..Frame::default() };
        let (nodes, _) = self.page.told_nodes(&Host, area, &mut Host, None).unwrap().unwrap();
        let instances = self.page.session().instances();
        let row = nodes.iter().position(|node| instances[node.instance as usize].identity == control);
        let done = row.is_some_and(|row| self.page.act_on_told(nodes, row, action, self.now, &mut Host).unwrap());
        if done {
            self.hear();
        }
        done
    }
}
