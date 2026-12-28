// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every case on the base form and on the native form, and one form against the
//! other on random programs.

/// Compile the cases for the forms of one module.
macro_rules! cases {
    ($form:ident) => {
        mod $form {
            use alloc::rc::Rc;
            use alloc::sync::Arc;
            use alloc::vec::Vec;
            use core::cell::{Cell, RefCell};
            use core::sync::atomic::{AtomicUsize, Ordering};
            use std::panic::{AssertUnwindSafe, catch_unwind};

            use crate::$form as form;

            /// Adds its name to a log when it is destroyed.
            struct Named(&'static str, Rc<RefCell<Vec<&'static str>>>);
            impl Drop for Named {
                fn drop(&mut self) {
                    self.1.borrow_mut().push(self.0);
                }
            }

            #[test]
            fn a_shrink_keeps_every_element_and_its_owner() {
                let shared = Rc::new(7);
                for (capacity, length) in [(9, 0), (9, 1), (9, 8), (9, 9), (4000, 3000)] {
                    let mut values = Vec::with_capacity(capacity);
                    values.resize_with(length, || (Rc::clone(&shared), [1_u8; 3]));
                    form::try_shrink_to_fit(&mut values).unwrap();
                    assert_eq!((values.len(), values.capacity()), (length, length));
                    assert!(values.iter().all(|(owner, _)| Rc::ptr_eq(owner, &shared)));
                    assert_eq!(Rc::strong_count(&shared), length + 1);
                }
                let mut none = Vec::from([(), ()]);
                form::try_shrink_to_fit(&mut none).unwrap();
                assert_eq!(none.len(), 2);
            }

            #[test]
            fn a_box_owns_its_value_once_at_any_layout() {
                #[repr(align(256))]
                struct Aligned(u8);
                let shared = Rc::new(7);
                let boxed = form::try_boxed_retaining(Rc::clone(&shared)).unwrap();
                assert_eq!((**boxed, Rc::strong_count(&shared)), (7, 2));
                drop(boxed);
                assert_eq!(Rc::strong_count(&shared), 1);
                assert!(form::try_boxed_retaining(()).is_ok());
                let aligned = form::try_boxed_retaining(Aligned(3)).ok().unwrap();
                assert_eq!((aligned.0, (&raw const *aligned).addr() % 256), (3, 0));
            }

            /// A factory that panics leaves nothing behind, and a value whose
            /// destructor panics leaves no storage.
            #[test]
            fn a_panic_in_a_factory_or_a_destructor_frees_the_storage() {
                struct Fails(Rc<Cell<u8>>);
                impl Drop for Fails {
                    fn drop(&mut self) {
                        self.0.set(self.0.get() + 1);
                        panic!("injected destructor panic");
                    }
                }
                let made: Result<_, _> = catch_unwind(|| {
                    form::Block::<[u64; 4]>::try_new_with(|| panic!("injected factory panic"))
                });
                assert!(made.is_err());
                let drops = Rc::new(Cell::new(0));
                let owner = form::Block::try_new_with(|| Fails(Rc::clone(&drops))).unwrap();
                assert!(catch_unwind(AssertUnwindSafe(|| drop(owner))).is_err());
                assert_eq!((drops.get(), Rc::strong_count(&drops)), (1, 1));
            }

            #[test]
            fn only_a_sole_owner_changes_a_value() {
                let mut owner = form::Block::try_new_with(|| 1).unwrap();
                *owner.get_mut().unwrap() = 2;
                let other = owner.try_clone().unwrap();
                assert!(owner.get_mut().is_none());
                assert!(form::Block::same(&owner, &other));
                assert_eq!((*other, owner.count()), (2, 2));
                drop(owner);
                assert_eq!((*other, other.count()), (2, 1));
            }

            #[test]
            fn only_a_sole_owner_changes_a_buffer() {
                let mut made = Vec::new();
                form::Range::try_each(2, 3, 0_u8, |range| made.push(range)).unwrap();
                let mut buffer = made.pop().unwrap();
                let mut lent = buffer.exclusive().unwrap();
                lent.words()[..2].copy_from_slice(&[3, 2]);
                lent.set_length(2);
                let other = buffer.try_clone().unwrap();
                assert!(buffer.exclusive().is_none());
                drop(buffer);
                assert_eq!(
                    (&*other, other.capacity(), &*made[0]),
                    (&[3, 2][..], 3, &[][..])
                );
            }

            fn ranges<T: Copy>(count: usize, capacity: usize, zero: T) -> Vec<form::Range<T>> {
                let mut made = Vec::new();
                form::Range::try_each(count, capacity, zero, |range| made.push(range)).unwrap();
                assert_eq!(made.len(), count);
                made
            }

            #[test]
            fn a_buffer_holds_words_of_any_layout_and_refuses_a_length_beyond_them() {
                #[derive(Clone, Copy)]
                #[repr(align(64))]
                struct Line(u8);
                for mut line in ranges(3, 2, Line(7)) {
                    let mut lent = line.exclusive().unwrap();
                    assert!(lent.words().iter().all(|line| line.0 == 7));
                    assert_eq!(lent.words().as_ptr().addr() % 64, 0);
                    lent.words()[1] = Line(8);
                    lent.set_length(2);
                    assert_eq!((line[0].0, line[1].0), (7, 8));
                }
                for (count, capacity) in [(0, 4), (2, 0)] {
                    assert!(
                        ranges(count, capacity, 0_u8)
                            .iter()
                            .all(|all| all.is_empty())
                    );
                }
                let mut units = ranges(2, 3, ()).pop().unwrap();
                units.exclusive().unwrap().set_length(3);
                assert_eq!((units.len(), units.capacity()), (3, 3));
                let beyond = catch_unwind(AssertUnwindSafe(|| {
                    units.exclusive().unwrap().set_length(4);
                }));
                assert!(beyond.is_err());
                assert_eq!(units.len(), 3);
            }

            /// Each thread changes one buffer of an array and shares it. The array ends
            /// with whichever handle is the last.
            #[test]
            #[cfg(not(target_family = "wasm"))]
            fn threads_divide_an_array_and_end_it_together() {
                std::thread::scope(|scope| {
                    for (index, mut buffer) in ranges(4, 5, 0_usize).into_iter().enumerate() {
                        scope.spawn(move || {
                            let mut lent = buffer.exclusive().unwrap();
                            lent.words().fill(index);
                            lent.set_length(5);
                            let other = buffer.try_clone().unwrap();
                            let reader = std::thread::spawn(move || assert_eq!(*other, [index; 5]));
                            assert_eq!(*buffer, [index; 5]);
                            drop(buffer);
                            reader.join().unwrap();
                        });
                    }
                });
            }

            /// The value dies before the owner of its charge, and both only with
            /// the last handle.
            #[test]
            fn an_erased_owner_dies_after_its_value() {
                type Log = std::sync::Mutex<Vec<&'static str>>;
                struct Told(&'static str, Arc<Log>);
                impl Drop for Told {
                    fn drop(&mut self) {
                        self.1.lock().unwrap().push(self.0);
                    }
                }
                let log = Arc::new(Log::default());
                let made = form::OwnedBlock::try_new_with(|| {
                    let value = Told("value", Arc::clone(&log));
                    (value, (Told("owner", Arc::clone(&log)), [0_u64; 9]))
                });
                let owned = made.unwrap();
                let other = owned.try_clone().unwrap();
                drop(owned);
                assert_eq!(other.0, "value");
                assert!(log.lock().unwrap().is_empty());
                std::thread::scope(|scope| scope.spawn(move || drop(other)).join().unwrap());
                assert_eq!(*log.lock().unwrap(), ["value", "owner"]);
            }

            #[test]
            fn a_view_keeps_the_whole_value_alive() {
                let log = Rc::default();
                let whole =
                    form::Block::try_new_with(|| (Named("value", Rc::clone(&log)), [4_u8, 5, 6]));
                let part = form::View::new(whole.unwrap(), |whole| &whole.1);
                let second = part.try_project(|all| all.get(1)).unwrap().unwrap();
                assert_eq!(second.owner().count(), 2);
                assert!(part.try_project(|all| all.get(3)).unwrap().is_none());
                assert_eq!(second.owner().count(), 2);
                let other = second.try_clone().unwrap();
                drop((part, second));
                assert_eq!((*other, other.owner().count()), (5, 1));
                assert!(log.borrow().is_empty());
                drop(other);
                assert_eq!(*log.borrow(), ["value"]);
            }

            /// Owners and views are cloned, projected, read and given up by several
            /// threads at once.
            #[test]
            fn threads_share_owners_and_views() {
                struct Probe(Arc<AtomicUsize>, [u64; 3]);
                impl Drop for Probe {
                    fn drop(&mut self) {
                        self.0.fetch_add(1, Ordering::Relaxed);
                    }
                }
                let drops = Arc::new(AtomicUsize::new(0));
                let make = || Probe(Arc::clone(&drops), [1, 2, 3]);
                let block = form::Block::try_new_with(make).unwrap();
                let view = form::View::new(block.try_clone().unwrap(), |all| &all.1);
                let owned = form::OwnedBlock::try_new_with(|| ((make(), 5_u8), 6_u8)).unwrap();
                std::thread::scope(|scope| {
                    for _ in 0..4 {
                        let block = block.try_clone().unwrap();
                        let view = view.try_clone().unwrap();
                        let owned = owned.try_clone().unwrap();
                        let steps = if cfg!(miri) { 20 } else { 2000 };
                        scope.spawn(move || {
                            for _ in 0..steps {
                                let second = view.try_project(|all| all.get(1)).unwrap();
                                assert_eq!(second.as_deref(), Some(&2));
                                assert_eq!(block.try_clone().unwrap().1, [1, 2, 3]);
                                assert_eq!(owned.try_clone().unwrap().1, 5);
                            }
                        });
                    }
                    drop((block, view, owned));
                });
                assert_eq!(drops.load(Ordering::Relaxed), 2);
            }
        }
    };
}

/// Compile one random program for the forms of one module.
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
macro_rules! programs {
    ($name:ident, $form:ident) => {
        mod $name {
            use alloc::string::String;
            use alloc::vec::Vec;
            use core::fmt::Write as _;

            use crate::$form as form;

            /// Everything that a random program over the forms lets a caller see.
            pub(crate) fn observe(seed: u64) -> String {
                let mut state = seed;
                let mut pick = move |below: usize| {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    usize::try_from(state >> 33).unwrap() % below
                };
                let mut out = String::new();
                let mut values: Vec<(u16, u8)> = Vec::new();
                let mut blocks = Vec::from([form::Block::try_new_with(|| [0_u32; 4]).unwrap()]);
                let mut views = Vec::new();
                for step in 0..24_u16 {
                    match pick(7) {
                        0 => {
                            let count = pick(300);
                            values.extend((0..count).map(|_| (step, 1)));
                        }
                        1 => form::try_shrink_to_fit(&mut values).unwrap(),
                        2 => {
                            let count = pick(300);
                            let boxed = form::try_boxed_retaining([step; 5]).unwrap();
                            values.truncate(count);
                            write!(out, "{boxed:?}").unwrap();
                        }
                        3 => {
                            let owner = blocks[pick(blocks.len())].try_clone().unwrap();
                            blocks.push(owner);
                        }
                        4 => {
                            let at = pick(blocks.len());
                            let count = blocks[at].count();
                            let changed = blocks[at].get_mut().map(|all| all[0] += 1);
                            write!(out, "{count} {changed:?} {:?}", *blocks[at]).unwrap();
                            if blocks.len() > 1 {
                                drop(blocks.swap_remove(at));
                            }
                        }
                        5 => {
                            let owner = blocks[pick(blocks.len())].try_clone().unwrap();
                            views.push(form::View::new(owner, |all| all));
                            let at = pick(6);
                            let view = &views[pick(views.len())];
                            let part = view.try_project(move |all| all.get(at)).unwrap();
                            write!(out, "{:?} {}", part.as_deref(), view.owner().count()).unwrap();
                            if pick(2) == 0 {
                                views.clear();
                            }
                        }
                        _ => {}
                    }
                    writeln!(out, " {values:?} {} {}", values.capacity(), blocks.len()).unwrap();
                }
                out
            }
        }
    };
}

cases!(base);
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
cases!(kernel);
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
programs!(on_base, base);
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
programs!(on_kernel, kernel);

/// Both forms show a caller the same values, capacities, counts and owners.
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
#[test]
fn both_forms_agree_on_random_programs() {
    let programs = if cfg!(miri) { 3 } else { 1000 };
    for seed in 0..programs {
        assert_eq!(
            on_base::observe(seed),
            on_kernel::observe(seed),
            "program {seed}"
        );
    }
}
