use std::ops::Range;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::NSObject;
use objc2_ui_kit::{UITextPosition, UITextRange};

define_class!(
    #[unsafe(super(UITextPosition, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HerdrTextPosition"]
    #[ivars = usize]
    struct Position;
);

define_class!(
    #[unsafe(super(UITextRange, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HerdrTextRange"]
    #[ivars = Range<usize>]
    struct Span;

    impl Span {
        #[unsafe(method_id(start))]
        fn start(&self) -> Retained<UITextPosition> {
            position(self.mtm(), self.ivars().start)
        }

        #[unsafe(method_id(end))]
        fn end(&self) -> Retained<UITextPosition> {
            position(self.mtm(), self.ivars().end)
        }

        #[unsafe(method(isEmpty))]
        fn is_empty(&self) -> bool {
            self.ivars().is_empty()
        }
    }
);

pub fn position(mtm: MainThreadMarker, at: usize) -> Retained<UITextPosition> {
    let this = Position::alloc(mtm).set_ivars(at);
    let this: Retained<Position> = unsafe { msg_send![super(this), init] };
    this.into_super()
}

pub fn range(mtm: MainThreadMarker, range: Range<usize>) -> Retained<UITextRange> {
    let this = Span::alloc(mtm).set_ivars(range);
    let this: Retained<Span> = unsafe { msg_send![super(this), init] };
    this.into_super()
}

pub fn offset(position: &UITextPosition) -> usize {
    position
        .downcast_ref::<Position>()
        .map_or(0, |position| *position.ivars())
}

pub fn offsets(range: &UITextRange) -> Range<usize> {
    range
        .downcast_ref::<Span>()
        .map_or(0..0, |span| span.ivars().clone())
}
