// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Containers drawn from the theme, each its headless behaviour plus its look: the disclosure
//! group's ([disclosure]), the list's styles ([list]), the menus' ([menu]), a popover ([popover])
//! and the picker's menu style ([popup]), pages pushed inside a view ([navigation]), tabs ([tabs]),
//! a resizable split ([split]) and the window's toolbar ([toolbar]). The scroll area, which menus
//! and lists scroll in, is the behaviours' ([super::behavior], [super::Ui::scroll_area]), drawn as
//! the environment says ([super::ScrollerKnob]). They plug into the [super::Ui] as add-ons: a menu
//! tells its items about itself through [super::Ui::slot].

pub(crate) mod disclosure;
pub(crate) mod list;
pub(crate) mod menu;
pub(crate) mod navigation;
pub(crate) mod popover;
pub(crate) mod popup;
pub(crate) mod split;
pub(crate) mod tabs;
pub(crate) mod toolbar;

pub use disclosure::AutomaticDisclosureGroupStyle;
pub use list::{InsetGroupedListStyle, InsetListStyle};
pub use menu::DefaultMenuStyle;
pub use popup::MenuPickerStyle;
pub use split::{Split, ThinSplitStyle};
pub use tabs::Tabs;
pub use toolbar::{ToolbarItemPlacement, ToolbarTitleDisplayMode};
