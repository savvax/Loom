use gpui::{BackdropEffect, EffectBinding, EffectBlend, EffectStep, EffectTarget};
use std::rc::Rc;

pub(super) fn join(effect: &mut BackdropEffect) {
    let count = effect
        .steps
        .iter()
        .take_while(|s| matches!(s, EffectStep::Compute { .. }))
        .count();
    let Some((body, overlays)) = effect.steps[count..].split_first_mut() else {
        return;
    };
    let EffectStep::Draw {
        fragment: name,
        bindings: glass,
        target: EffectTarget::Frame,
        area,
        vertices,
        blend: EffectBlend::SourceOver,
        ..
    } = body
    else {
        return;
    };
    if *name != "glass_frag" {
        return;
    }
    let [
        EffectBinding::Texture(_),
        _,
        EffectBinding::Uniform(u),
        _,
        EffectBinding::Image(field),
        EffectBinding::Uniform(q),
    ] = glass.as_slice()
    else {
        return;
    };
    let overlay = |step: &EffectStep, expected: &str| {
        let EffectStep::Draw {
            fragment,
            bindings,
            target: EffectTarget::Frame,
            area: next,
            vertices: range,
            blend: EffectBlend::Replace,
            ..
        } = step
        else {
            return None;
        };
        let [
            EffectBinding::Frame,
            _,
            EffectBinding::Uniform(v),
            values,
            EffectBinding::Image(other),
            EffectBinding::Uniform(r),
        ] = bindings.as_slice()
        else {
            return None;
        };
        (*fragment == expected
            && area == next
            && vertices == range
            && u == v
            && q == r
            && Rc::ptr_eq(field, other))
        .then(|| values.clone())
    };
    let (rim, tint) = match overlays {
        [rim] => (rim, None),
        [tint, rim] => {
            let Some(values) = overlay(tint, "tint_frag") else {
                return;
            };
            (rim, Some(values))
        }
        _ => return,
    };
    let Some(values) = overlay(rim, "rim_frag") else {
        return;
    };
    glass[3] = values;
    glass.push(EffectBinding::FramePixel);
    glass.push(tint.unwrap_or_else(|| EffectBinding::Uniform(Rc::new([0.; 52]))));
    *name = "glass_rim_frag";
    effect.steps.truncate(count + 1);
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame_draw_for_the_body_and_rim() {
        let mut effect = super::super::lens_sample().unwrap();
        join(&mut effect);
        assert_eq!(
            effect
                .steps
                .iter()
                .filter(|s| s.target() == EffectTarget::Frame)
                .count(),
            1
        );
        let Some(EffectStep::Draw {
            fragment: "glass_rim_frag",
            bindings,
            ..
        }) = effect.steps.last()
        else {
            panic!()
        };
        assert!(matches!(bindings.as_slice(), [.., EffectBinding::FramePixel, EffectBinding::Uniform(v)] if v.as_ref() == [0.; 52]));
    }
}
