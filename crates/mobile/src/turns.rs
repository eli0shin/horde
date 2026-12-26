use std::cell::RefCell;
use std::collections::VecDeque;

type Turn<T> = Box<dyn FnOnce(&mut T)>;

/// UIKit can call back into the app from inside a call the app made to it: closing the keyboard
/// first types every key still queued.
pub struct Turns<T> {
    host: RefCell<Option<T>>,
    waiting: RefCell<VecDeque<Turn<T>>>,
}

impl<T> Turns<T> {
    pub const fn new() -> Turns<T> {
        Turns {
            host: RefCell::new(None),
            waiting: RefCell::new(VecDeque::new()),
        }
    }

    pub fn install(&self, host: T) {
        *self.host.borrow_mut() = Some(host);
    }

    pub fn busy(&self) -> bool {
        self.host.try_borrow_mut().is_err()
    }

    pub fn take(&self, turn: impl FnOnce(&mut T) + 'static) {
        if self.busy() {
            self.waiting.borrow_mut().push_back(Box::new(turn));
            return;
        }
        self.ask(turn);
    }

    /// `None` when there is no host, or it's in the middle of a turn.
    pub fn ask<R>(&self, question: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut host = self.host.try_borrow_mut().ok()?;
        let host = host.as_mut()?;
        let answer = question(host);
        while let Some(turn) = self.next() {
            turn(host);
        }
        Some(answer)
    }

    fn next(&self) -> Option<Turn<T>> {
        self.waiting.borrow_mut().pop_front()
    }
}

impl<T> Default for Turns<T> {
    fn default() -> Self {
        Turns::new()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    fn typed(turns: &Rc<Turns<String>>, text: &'static str) {
        turns.take(move |host| host.push_str(text));
    }

    #[test]
    fn letters_typed_during_a_turn_arrive_after_it_in_order() {
        let turns = Rc::new(Turns::new());
        turns.install(String::new());
        typed(&turns, "a");
        let keyboard = turns.clone();
        turns.take(move |host| {
            typed(&keyboard, "b");
            typed(&keyboard, "c");
            host.push('|');
        });
        typed(&turns, "d");
        assert_eq!(turns.ask(|host| host.clone()).unwrap(), "a|bcd");
    }

    #[test]
    fn a_letter_typed_while_a_waiting_one_is_handled_goes_after_the_ones_before_it() {
        let turns = Rc::new(Turns::new());
        turns.install(String::new());
        let (outer, inner) = (turns.clone(), turns.clone());
        turns.take(move |_| {
            outer.take(move |host| {
                typed(&inner, "c");
                host.push('a');
            });
            typed(&outer, "b");
        });
        assert_eq!(turns.ask(|host| host.clone()).unwrap(), "abc");
    }

    #[test]
    fn a_question_asked_during_a_turn_has_no_answer_and_letters_typed_during_one_arrive() {
        let turns = Rc::new(Turns::new());
        assert_eq!(turns.ask(|host: &mut String| host.len()), None);
        turns.install(String::new());
        let asked = turns.ask(|_| {
            typed(&turns, "a");
            turns.ask(|host| host.len())
        });
        assert_eq!(asked, Some(None));
        assert_eq!(turns.ask(|host| host.clone()).unwrap(), "a");
    }
}
