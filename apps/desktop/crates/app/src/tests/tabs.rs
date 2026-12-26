use super::*;

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };
/// The button at the end of the tabs starts this far from the last one.
const NEW: f32 = 18.0;

impl Driver {
    /// The ship of each tab, or 0 without one, and the place of the one that is shown.
    fn tabs(&mut self) -> (Vec<i32>, usize) {
        let (shared, _) = self.parts();
        self.cx.update(|cx| {
            let tabs = shared.session.read(cx).tabs();
            let ships = tabs.all().iter().map(|tab| tab.fit().map_or(0, |fit| fit.ship.type_id)).collect();
            (ships, tabs.all().iter().position(|tab| tab.id == tabs.active().id).unwrap())
        })
    }

    /// The places of the tabs in the row, with their left and right.
    fn row(&mut self) -> Vec<(usize, f32, f32)> {
        let row = self.window.update(&mut self.cx, |root, _, _| root.tabs().clone()).unwrap();
        self.cx.update(|cx| row.read(cx).drawn().to_vec())
    }

    fn in_row(&mut self, x: f32) -> Point<Pixels> {
        point(px(x), px(HEIGHT - 14.0)) * self.arrangement().panel
    }

    /// The middle of a tab, which is in the row.
    fn tab(&mut self, index: usize) -> Point<Pixels> {
        let (_, left, right) = *self.row().iter().find(|(place, ..)| *place == index).unwrap();
        self.in_row((left + right) / 2.0)
    }

    fn cross(&mut self, index: usize) -> Point<Pixels> {
        let (.., right) = *self.row().iter().find(|(place, ..)| *place == index).unwrap();
        self.in_row(right - 12.0)
    }

    fn middle_click(&mut self, position: Point<Pixels>) {
        self.move_to(position, false);
        self.press(position, MouseButton::Middle, NONE, 1);
        self.release(position, MouseButton::Middle, NONE, 1);
    }

    fn open_tabs(&mut self, fits: &[&str]) {
        for fit in fits {
            self.paste(fit);
        }
        self.settle();
    }
}

const RIFTER_ID: i32 = 587;
const VEXOR_ID: i32 = 626;
const DRAKE_ID: i32 = 24698;
const THREE: [&str; 3] = ["[Rifter, One]", "[Vexor, Two]", "[Drake, Three]"];

#[test]
fn opens_shows_and_closes_tabs() {
    let mut driver = Driver::start("tabs");
    driver.settle();
    assert_eq!(driver.tabs(), (vec![0], 0));
    // Into the empty one, and then into new ones.
    driver.open_tabs(&THREE);
    assert_eq!(driver.tabs(), (vec![RIFTER_ID, VEXOR_ID, DRAKE_ID], 2));

    let first = driver.tab(0);
    driver.click(first, NONE);
    assert_eq!((driver.tabs().1, driver.ship()), (0, Some(RIFTER_ID)));
    // One that is not shown, and then the one that is.
    let last = driver.tab(2);
    driver.middle_click(last);
    assert_eq!(driver.tabs(), (vec![RIFTER_ID, VEXOR_ID], 0));
    let cross = driver.cross(0);
    driver.click(cross, NONE);
    assert_eq!(driver.tabs(), (vec![VEXOR_ID], 0));

    let (.., right) = driver.row()[0];
    let new = driver.in_row(right + NEW);
    driver.click(new, NONE);
    assert_eq!(driver.tabs(), (vec![VEXOR_ID, 0], 1));
    driver.settle();
    driver.screenshot("tabs-new");
    for _ in 0..3 {
        driver.key("ctrl-w");
    }
    assert_eq!(driver.tabs(), (vec![0], 0));
    for _ in 0..4 {
        driver.key("ctrl-shift-t");
    }
    assert_eq!(driver.tabs(), (vec![RIFTER_ID, VEXOR_ID, DRAKE_ID], 2));
    assert_eq!(driver.ship(), Some(DRAKE_ID));
}

#[test]
fn opens_from_the_item_browser_in_a_new_tab() {
    let mut driver = Driver::start("tabs-browser");
    driver.settle();
    driver.search("rifter");
    driver.click(FIRST_ROW, NONE);
    driver.click(below(1.0), NONE);
    let (hull, button) = (below(2.2), point(px(390.0), below(2.2).y));
    driver.click(button, NONE);
    assert_eq!(driver.tabs(), (vec![RIFTER_ID], 0));
    driver.click(button, Modifiers::control());
    assert_eq!(driver.tabs(), (vec![RIFTER_ID; 2], 1));
    driver.middle_click(button);
    driver.middle_click(hull);
    driver.click(hull, Modifiers::control());
    assert_eq!(driver.tabs(), (vec![RIFTER_ID; 5], 4));

    // Which left the hull closed: a click opens it, with what is saved for it.
    let (shared, _) = driver.parts();
    let fit = fitting::Fit { name: Some("Saved".to_owned()), ..fitting::empty_fit(RIFTER_ID) };
    driver.cx.update(|cx| shared.session.update(cx, |session, cx| session.save(fit, cx))).unwrap();
    driver.draw();
    driver.click(hull, NONE);
    let saved = point(px(140.0), below(3.7).y);
    let name = |driver: &mut Driver| {
        driver.cx.update(|cx| shared.session.read(cx).simulation().and_then(|current| current.fit().name.clone()))
    };
    driver.click(saved, NONE);
    assert_eq!((driver.tabs().0.len(), name(&mut driver).as_deref()), (5, Some("Saved")));
    driver.click(saved, Modifiers::control());
    driver.middle_click(saved);
    assert_eq!((driver.tabs(), name(&mut driver).as_deref()), ((vec![RIFTER_ID; 7], 6), Some("Saved")));
    driver.settle();
    driver.screenshot("tabs-browser");

    // A drag stays in the tab, also with the key held.
    driver.search("vexor");
    driver.click(FIRST_ROW, NONE);
    driver.click(below(1.0), NONE);
    let middle = driver.on_wheel((0.0, 0.0));
    driver.drag(hull, middle);
    driver.release(middle, MouseButton::Left, Modifiers::control(), 1);
    assert_eq!((driver.tabs().0.len(), driver.ship()), (7, Some(VEXOR_ID)));
}

#[test]
fn keys_work_while_searching() {
    let mut driver = Driver::start("tabs-keys");
    driver.settle();
    driver.open_tabs(&THREE);
    driver.search("rifter");
    let (shared, _) = driver.parts();
    let focused = |driver: &mut Driver| {
        driver.cx.update_window(driver.window.into(), |_, window, cx| window.focused(cx)).unwrap().unwrap()
    };
    let search = focused(&mut driver);
    for (key, shown) in [
        ("ctrl-tab", 0),
        ("ctrl-tab", 1),
        ("ctrl-shift-tab", 0),
        ("ctrl-shift-tab", 2),
        ("ctrl-2", 1),
        ("ctrl-9", 2),
        ("ctrl-1", 0),
        ("ctrl-8", 0),
    ] {
        driver.key(key);
        assert_eq!(driver.tabs().1, shown, "{key}");
        assert!(focused(&mut driver) == search, "{key} takes the keys");
    }
    driver.key("ctrl-t");
    assert_eq!(driver.tabs(), (vec![RIFTER_ID, VEXOR_ID, DRAKE_ID, 0], 3));
    driver.key("ctrl-f4");
    driver.key("ctrl-w");
    assert_eq!(driver.tabs(), (vec![RIFTER_ID, VEXOR_ID], 1));

    // The field still has its own keys.
    driver.paste("[Vexor, Not a fit here]");
    assert_eq!(driver.tabs().0.len(), 2);
    driver.key("tab");
    assert!(focused(&mut driver) != search);
    driver.key("shift-tab");
    assert!(focused(&mut driver) == search);

    // A dialog keeps them.
    driver.key("tab");
    driver.paste("[Not a ship, Test]");
    assert!(driver.cx.update(|cx| shared.overlays.read(cx).has_dialog()));
    for key in ["ctrl-w", "ctrl-t", "ctrl-tab", "ctrl-1", "ctrl-shift-t"] {
        driver.key(key);
    }
    assert_eq!(driver.tabs(), (vec![RIFTER_ID, VEXOR_ID], 1));
}

#[test]
fn drags_tabs_into_another_order() {
    let mut driver = Driver::start("tabs-drag");
    driver.settle();
    driver.open_tabs(&THREE);
    let (first, second, last) = (driver.tab(0), driver.tab(1), driver.tab(2));
    driver.drag(first, last + point(px(20.0), px(0.0)));
    driver.screenshot("tabs-drag");
    driver.drop(last + point(px(20.0), px(0.0)));
    assert_eq!(driver.tabs(), (vec![VEXOR_ID, DRAKE_ID, RIFTER_ID], 1));
    let last = driver.tab(2);
    driver.drag(last, second - point(px(40.0), px(0.0)));
    driver.drop(second - point(px(40.0), px(0.0)));
    assert_eq!(driver.tabs(), (vec![VEXOR_ID, RIFTER_ID, DRAKE_ID], 2));

    // Not onto the wheel or a bay, nor a hull onto the row.
    let before = driver.tabs();
    let (first, bay) = (driver.tab(0), driver.in_centre((28.0, 624.0)));
    for onto in [driver.on_wheel((0.0, 0.0)), driver.on_wheel((-136.9, -194.7)), bay] {
        driver.drag(first, onto);
        driver.drop(onto);
        assert_eq!(driver.tabs(), before);
    }
    driver.search("rifter");
    driver.click(FIRST_ROW, NONE);
    driver.click(below(1.0), NONE);
    driver.drag(below(2.2), first);
    driver.drop(first);
    assert_eq!(driver.tabs(), before);
    // And onto the wheel, below the row, it is one.
    let slot = driver.on_wheel((-136.9, -194.7));
    driver.drag(below(2.2), slot);
    driver.drop(slot);
    assert_eq!(driver.ship(), Some(RIFTER_ID));
}

#[test]
fn a_tab_has_its_own_history() {
    let mut driver = Driver::start("tabs-history");
    driver.settle();
    driver.paste(RIFTER);
    let (shared, _) = driver.parts();
    let history = |driver: &mut Driver| {
        driver.cx.update(|cx| {
            let history = shared.session.read(cx).history();
            (history.len(), history.position())
        })
    };
    let slot = driver.on_wheel((-136.9, -194.7));
    driver.click(slot, NONE);
    assert_eq!((history(&mut driver), driver.state(Slot::High(0))), ((2, 1), Some(State::Overload)));
    driver.paste("[Vexor, Two]");
    assert_eq!(history(&mut driver), (1, 0));
    driver.key("ctrl-1");
    assert_eq!(history(&mut driver), (2, 1));
    driver.cx.update(|cx| shared.session.update(cx, |session, cx| session.go_to(0, cx)));
    assert_eq!(driver.state(Slot::High(0)), Some(State::Active));
    driver.key("ctrl-w");
    assert_eq!((history(&mut driver), driver.ship()), ((1, 0), Some(VEXOR_ID)));
    driver.key("ctrl-shift-t");
    assert_eq!((history(&mut driver), driver.state(Slot::High(0))), ((2, 0), Some(State::Active)));
}

#[test]
fn what_is_of_a_fit_closes_with_its_tab() {
    let mut driver = Driver::start("tabs-closes");
    driver.settle();
    driver.open_tabs(&["[Vexor, One]\n\n\n\n\nDamage Control II x1", "[Vexor, Two]\n\n\n\n\nDamage Control II x1"]);
    let (shared, layout) = driver.parts();

    // A name and a count that are typed in go to neither fit.
    let name = point(px(470.0), px(HEIGHT + 78.0));
    driver.click(name, NONE);
    driver.paste("Renamed");
    driver.key("ctrl-1");
    driver.settle();
    let bay = driver.in_centre((28.0, 624.0));
    driver.click(bay, NONE);
    driver.click(COUNT, NONE);
    driver.key("ctrl-a");
    driver.paste("7");
    driver.settle();
    driver.screenshot("tabs-bay");
    driver.key("ctrl-2");
    driver.settle();
    driver.screenshot("tabs-bay-closed");
    let fits = driver.cx.update(|cx| {
        let fits = shared.session.read(cx).tabs().all().iter().map(|tab| tab.fit().unwrap());
        fits.map(|fit| (fit.name.clone().unwrap(), fit.items[0].quantity)).collect::<Vec<_>>()
    });
    assert_eq!(fits, [("One".to_owned(), 1), ("Two".to_owned(), 1)]);

    // A card, and a menu.
    let info = driver.in_centre((20.0, 78.0));
    driver.click(info, NONE);
    assert!(driver.cx.update(|cx| layout.read(cx).informing(cx).is_some()));
    driver.key("ctrl-tab");
    assert!(driver.cx.update(|cx| layout.read(cx).informing(cx).is_none()));
    let hull = driver.on_wheel((0.0, 0.0));
    driver.press(hull, MouseButton::Right, NONE, 1);
    assert!(driver.cx.update(|cx| shared.overlays.read(cx).is_open()));
    driver.key("ctrl-tab");
    assert!(!driver.cx.update(|cx| shared.overlays.read(cx).is_open()));

    // A preview, and what is carried.
    driver.show(Listing::Modules);
    driver.search("damage control ii");
    driver.move_to(FIRST_ROW, false);
    let previews = |driver: &mut Driver| driver.cx.update(|cx| shared.session.read(cx).is_preview());
    assert!(previews(&mut driver));
    driver.key("ctrl-tab");
    assert!(!previews(&mut driver));
    let low = driver.on_wheel((143.6, 189.8));
    driver.drag(FIRST_ROW, low);
    driver.key("ctrl-tab");
    driver.drop(low);
    assert_eq!(driver.type_in(Slot::Low(0)), None);
}

#[test]
fn a_late_killmail_replaces_nothing() {
    let killmail = r#"{"killmail_id": 1, "victim": {"ship_type_id": 587, "items": []}}"#;
    let mut driver = Driver::online("tabs-killmail", Arc::new(Fake { killmail: Some(killmail), ..Fake::default() }));
    driver.settle();
    let (shared, _) = driver.parts();
    driver.cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("killmail:1/ab".to_owned())));
    let paste = Keystroke::parse("ctrl-v").unwrap();
    // Before the answer is there, as nothing in the background has run yet.
    driver
        .cx
        .update_window(driver.window.into(), |_, window, cx| {
            window.dispatch_keystroke(paste, cx);
            shared.session.update(cx, |session, cx| session.open(fitting::empty_fit(VEXOR_ID), cx));
        })
        .unwrap();
    driver.settle();
    assert_eq!(driver.tabs(), (vec![VEXOR_ID, RIFTER_ID], 1));
}

#[test]
fn hidden_tabs_follow_what_is_shared() {
    let mut driver = Driver::start("tabs-shared");
    driver.settle();
    driver.open_tabs(&THREE);
    let (shared, _) = driver.parts();
    let calculated = |driver: &mut Driver| {
        driver.cx.update(|cx| {
            let tabs = shared.session.read(cx).tabs().all();
            tabs.iter().map(|tab| tab.simulation.is_some()).collect::<Vec<_>>()
        })
    };
    assert_eq!(calculated(&mut driver), [true; 3]);
    driver.cx.update(|cx| shared.session.update(cx, |session, cx| session.change_profiles(|_| (), cx)));
    assert_eq!(calculated(&mut driver), [false, false, true]);
    driver.key("ctrl-1");
    assert_eq!((calculated(&mut driver), driver.ship()), (vec![true, false, true], Some(RIFTER_ID)));
    let data = driver.cx.update(|cx| shared.session.read(cx).data().unwrap().clone());
    driver.cx.update(|cx| shared.session.update(cx, |session, cx| session.set_data(data, cx)));
    assert_eq!(calculated(&mut driver), [true, false, false]);
    driver.settle();
}

const MANY: [&str; 13] = [
    "[Vexor, Full]",
    "[Caracal, Nullsec ratting, rapid lights and a long name]",
    "[Rifter, ]",
    "[Svipul, Dual web Svipul]",
    "[Thanatos, Ratting Thanatos]",
    "[Astrahus, Home Astrahus]",
    "[Vexor, ]",
    "[Rifter, Solo Rifter]",
    "[Tengu, PvE Tengu]",
    "[Drake, ]",
    "[Drake, Passive Drake for missions]",
    "[Rifter, Cheap tackle for the fleet]",
    "[Vexor, Kite Vexor]",
];

#[test]
fn lists_the_tabs_that_do_not_fit() {
    let mut driver = Driver::start("tabs-many");
    driver.settle();
    driver.open_tabs(&MANY[..3]);
    driver.key("ctrl-t");
    // The first is saved.
    let (shared, _) = driver.parts();
    let fit = driver.cx.update(|cx| shared.session.read(cx).tabs().all()[0].fit().cloned()).unwrap();
    driver.cx.update(|cx| shared.session.update(cx, |session, cx| session.save(fit, cx))).unwrap();
    driver.key("ctrl-1");
    driver.settle();
    driver.screenshot("tabs-few");
    let widths = |driver: &mut Driver| driver.row().iter().map(|(_, left, right)| right - left).collect::<Vec<_>>();
    let before = widths(&mut driver);
    assert_eq!(before[1], 192.0);
    // Nothing moves on hover, or when another is shown.
    let second = driver.tab(1);
    driver.move_to(second, false);
    driver.screenshot("tabs-hover");
    driver.click(second, NONE);
    let cross = driver.cross(2);
    driver.move_to(cross, false);
    driver.screenshot("tabs-hover-cross");
    assert_eq!(widths(&mut driver), before);

    driver.key("ctrl-w");
    driver.key("ctrl-w");
    driver.key("ctrl-w");
    driver.open_tabs(&MANY[1..]);
    driver.key("ctrl-1");
    driver.settle();
    let row = driver.row();
    assert!(row.len() < MANY.len() && widths(&mut driver).iter().all(|&width| width <= 128.0));
    let more = driver.in_row(row.last().unwrap().2 + 26.0);
    driver.click(more, NONE);
    driver.screenshot("tabs-many");
    // The keys walk it, and the active tab is in the row wherever it is.
    driver.key("up");
    driver.key("enter");
    driver.settle();
    driver.screenshot("tabs-many-last");
    assert_eq!((driver.tabs().1, driver.row().last().unwrap().0), (MANY.len() - 1, MANY.len() - 1));
    // A click opens the list, and the next one closes it.
    let (.., right) = *driver.row().last().unwrap();
    let more = driver.in_row(right + 26.0);
    for open in [true, false] {
        driver.click(more, NONE);
        assert_eq!(driver.cx.update(|cx| shared.overlays.read(cx).is_open()), open);
    }
}

#[test]
fn lays_out_the_tabs_in_a_small_window() {
    let min = Layout::default().min_size();
    for (size, name) in [((1000.0, 600.0), "tabs-narrow"), (min, "tabs-smallest")] {
        let mut driver = Driver::sized("tabs-narrow", size);
        driver.settle();
        driver.open_tabs(&MANY);
        if size == min {
            for tab in [BROWSER_TAB, STATISTICS_TAB] {
                let tab = driver.in_centre(tab);
                driver.click(tab, NONE);
            }
            driver.settle();
            assert!((driver.arrangement().panel - 0.6).abs() < 0.001);
        }
        driver.screenshot(name);
        let first = driver.tab(0);
        driver.click(first, NONE);
        assert_eq!(driver.tabs().1, 0);
        let gun = driver.on_wheel((-136.9, -194.7));
        driver.press(gun, MouseButton::Right, NONE, 1);
        let (shared, _) = driver.parts();
        assert!(driver.cx.update(|cx| shared.overlays.read(cx).is_open()));
    }
}
