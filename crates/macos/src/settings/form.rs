//! The parts pages are made of: groups of rows, as in System Settings, from standard controls only,
//! so they follow the appearance, the accent color and the accessibility options of macOS

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSEdgeInsets, NSSize, NSString};

/// Of every page
pub const WIDTH: f64 = 480.0;
const MARGIN: f64 = 20.0;
pub const INNER_WIDTH: f64 = WIDTH - 2.0 * MARGIN;
const ROW_PADDING: f64 = 12.0;

pub fn text(string: &str) -> Retained<NSString> {
    NSString::from_str(string)
}

pub fn label(mtm: MainThreadMarker, string: &str) -> Retained<NSTextField> {
    NSTextField::labelWithString(&text(string), mtm)
}

/// Smaller and paler, on as many lines as it takes
pub fn caption(mtm: MainThreadMarker, string: &str, width: f64) -> Retained<NSTextField> {
    let caption = NSTextField::wrappingLabelWithString(&text(string), mtm);
    caption.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    caption.setTextColor(Some(&NSColor::secondaryLabelColor()));
    caption.setSelectable(false);
    caption.setPreferredMaxLayoutWidth(width);
    caption
}

pub fn button(
    mtm: MainThreadMarker,
    title: &str,
    target: &AnyObject,
    action: objc2::runtime::Sel,
) -> Retained<NSButton> {
    // SAFETY: the target has this action, which takes the sender
    unsafe {
        NSButton::buttonWithTitle_target_action(&text(title), Some(target), Some(action), mtm)
    }
}

pub fn popup(
    mtm: MainThreadMarker,
    names: &[&str],
    target: &AnyObject,
    action: objc2::runtime::Sel,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    for name in names {
        popup.addItemWithTitle(&text(name));
    }
    // SAFETY: the target outlives the window, and has this action, which takes the sender
    unsafe {
        popup.setTarget(Some(target));
        popup.setAction(Some(action));
    }
    popup
}

pub fn stack(
    mtm: MainThreadMarker,
    orientation: NSUserInterfaceLayoutOrientation,
    spacing: f64,
    views: &[&NSView],
) -> Retained<NSStackView> {
    let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    stack.setOrientation(orientation);
    stack.setSpacing(spacing);
    stack.setAlignment(
        if orientation == NSUserInterfaceLayoutOrientation::Vertical {
            NSLayoutAttribute::Leading
        } else {
            NSLayoutAttribute::CenterY
        },
    );
    stack
}

pub fn across(mtm: MainThreadMarker, views: &[&NSView]) -> Retained<NSStackView> {
    stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Horizontal,
        8.0,
        views,
    )
}

pub fn fix_width(view: &NSView, width: f64) {
    view.widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
}

pub fn fix_height(view: &NSView, height: f64) {
    view.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
}

/// What it is on the left, with a note under it if there is one, and the control on the right
pub fn row(
    mtm: MainThreadMarker,
    name: &str,
    note: &str,
    control: &NSView,
) -> Retained<NSStackView> {
    named_row(mtm, name, note, control).0
}

/// Also what shows the name, to change it later
pub fn named_row(
    mtm: MainThreadMarker,
    name: &str,
    note: &str,
    control: &NSView,
) -> (Retained<NSStackView>, Retained<NSTextField>) {
    let name = label(mtm, name);
    // Read out with the control by VoiceOver
    // SAFETY: both are views of the same window
    unsafe { control.setAccessibilityTitleUIElement(Some(&name)) };
    let words = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        2.0,
        &[&name],
    );
    if !note.is_empty() {
        words.addArrangedSubview(&caption(mtm, note, INNER_WIDTH - 90.0));
    }
    let row = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Horizontal,
        12.0,
        &[&words],
    );
    row.addView_inGravity(control, NSStackViewGravity::Trailing);
    row.setEdgeInsets(NSEdgeInsets {
        top: 8.0,
        left: ROW_PADDING,
        bottom: 8.0,
        right: ROW_PADDING,
    });
    fix_width(&row, INNER_WIDTH);
    row.heightAnchor()
        .constraintGreaterThanOrEqualToConstant(40.0)
        .setActive(true);
    (row, name)
}

/// Rows in a box, with lines between them
pub fn group(mtm: MainThreadMarker, rows: &[&NSView]) -> Retained<NSBox> {
    let inside = stack(mtm, NSUserInterfaceLayoutOrientation::Vertical, 0.0, &[]);
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            let line = NSBox::new(mtm);
            line.setBoxType(NSBoxType::Separator);
            let indented = across(mtm, &[&line]);
            indented.setEdgeInsets(NSEdgeInsets {
                top: 0.0,
                left: ROW_PADDING,
                bottom: 0.0,
                right: ROW_PADDING,
            });
            fix_width(&line, INNER_WIDTH - 2.0 * ROW_PADDING);
            inside.addArrangedSubview(&indented);
        }
        inside.addArrangedSubview(row);
    }
    let group = NSBox::new(mtm);
    group.setTitlePosition(NSTitlePosition::NoTitle);
    group.setContentViewMargins(NSSize::new(0.0, 0.0));
    group.setContentView(Some(&inside));
    // The box alone doesn't take the size of what is in it
    inside.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        inside
            .topAnchor()
            .constraintEqualToAnchor(&group.topAnchor()),
        inside
            .bottomAnchor()
            .constraintEqualToAnchor(&group.bottomAnchor()),
        inside
            .leadingAnchor()
            .constraintEqualToAnchor(&group.leadingAnchor()),
        inside
            .trailingAnchor()
            .constraintEqualToAnchor(&group.trailingAnchor()),
    ] {
        constraint.setActive(true);
    }
    group
}

/// The name of the group after it
pub fn heading(mtm: MainThreadMarker, string: &str) -> Retained<NSTextField> {
    let heading = label(mtm, string);
    heading.setFont(Some(
        &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
    ));
    heading
}

pub fn page(mtm: MainThreadMarker, parts: &[&NSView]) -> Retained<NSStackView> {
    let page = stack(mtm, NSUserInterfaceLayoutOrientation::Vertical, 12.0, parts);
    page.setEdgeInsets(NSEdgeInsets {
        top: MARGIN,
        left: MARGIN,
        bottom: MARGIN,
        right: MARGIN,
    });
    fix_width(&page, WIDTH);
    page
}

/// The page from the top of a view. A view controller holds its own view at the size it had, so the
/// page would not get any lower when a part of it is hidden, and stretch the others instead.
pub fn hang(mtm: MainThreadMarker, page: &NSView) -> Retained<NSView> {
    let holder = NSView::new(mtm);
    page.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder.addSubview(page);
    for constraint in [
        page.topAnchor()
            .constraintEqualToAnchor(&holder.topAnchor()),
        page.leadingAnchor()
            .constraintEqualToAnchor(&holder.leadingAnchor()),
    ] {
        constraint.setActive(true);
    }
    holder
}

/// What the page in there needs
pub fn size_in(holder: &NSView) -> NSSize {
    holder
        .subviews()
        .firstObject()
        .map_or(NSSize::ZERO, |page| page.fittingSize())
}

/// A list with a frame that scrolls. The delegate fills it in.
pub fn table(
    mtm: MainThreadMarker,
    columns: [(&str, f64); 2],
    height: f64,
) -> (Retained<NSScrollView>, Retained<NSTableView>) {
    let table = NSTableView::new(mtm);
    for (index, (name, width)) in columns.into_iter().enumerate() {
        let column =
            NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &text(&index.to_string()));
        column.setTitle(&text(name));
        column.setWidth(width);
        column.setEditable(false);
        table.addTableColumn(&column);
    }
    table.setUsesAlternatingRowBackgroundColors(true);
    table.setAllowsColumnReordering(false);
    table.setRowHeight(26.0);
    table.setStyle(NSTableViewStyle::FullWidth);
    table.setColumnAutoresizingStyle(
        NSTableViewColumnAutoresizingStyle::LastColumnOnlyAutoresizingStyle,
    );
    let scroll = NSScrollView::new(mtm);
    scroll.setDocumentView(Some(&table));
    scroll.setHasVerticalScroller(true);
    scroll.setBorderType(NSBorderType::BezelBorder);
    fix_width(&scroll, INNER_WIDTH);
    fix_height(&scroll, height);
    (scroll, table)
}

/// Text in the middle of the height of a row
pub fn cell(mtm: MainThreadMarker, view: &NSView) -> Retained<NSView> {
    let cell = NSView::new(mtm);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    cell.addSubview(view);
    for constraint in [
        view.centerYAnchor()
            .constraintEqualToAnchor(&cell.centerYAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor_constant(&cell.leadingAnchor(), 4.0),
        view.trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&cell.trailingAnchor(), -4.0),
    ] {
        constraint.setActive(true);
    }
    cell
}

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: objc2::runtime::Sel,
    key: &str,
) -> Retained<NSMenuItem> {
    // SAFETY: sent up the responder chain, to whoever has this standard action
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &text(title),
            Some(action),
            &text(key),
        )
    }
}

/// Without these, not even ⌘C and ⌘W work
pub fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    for (title, items) in [
        (
            "Gõ Rush",
            vec![
                menu_item(mtm, "Ẩn cài đặt", sel!(hide:), "h"),
                menu_item(mtm, "Đóng cài đặt", sel!(terminate:), "q"),
            ],
        ),
        (
            "Sửa",
            vec![
                menu_item(mtm, "Hoàn tác", sel!(undo:), "z"),
                menu_item(mtm, "Làm lại", sel!(redo:), "Z"),
                NSMenuItem::separatorItem(mtm),
                menu_item(mtm, "Cắt", sel!(cut:), "x"),
                menu_item(mtm, "Sao chép", sel!(copy:), "c"),
                menu_item(mtm, "Dán", sel!(paste:), "v"),
                menu_item(mtm, "Chọn tất cả", sel!(selectAll:), "a"),
            ],
        ),
        (
            "Cửa sổ",
            vec![
                menu_item(mtm, "Đóng", sel!(performClose:), "w"),
                menu_item(mtm, "Thu nhỏ", sel!(performMiniaturize:), "m"),
            ],
        ),
    ] {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &text(title));
        for item in items {
            menu.addItem(&item);
        }
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&menu));
        bar.addItem(&holder);
    }
    bar
}
