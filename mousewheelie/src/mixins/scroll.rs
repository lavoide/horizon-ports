// MixinAbstractContainerScreen.mouseWheelie_onMouseScroll: the wheel over a slot.
fn mw_scroll(game: &mut Game<'_>, delta: f32) -> core::ops::ControlFlow<()> {
    crate::game::mousewheelie::scroll(game, delta)
}
