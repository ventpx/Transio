//! Read only the selected range via the macOS Accessibility API. Automatic polling
//! never presses keys, changes the clipboard, prompts for permission or reads AXValue.
use crate::SelectionError;
use accessibility::{AXAttribute, AXUIElement};
use accessibility_sys::{
    AXUIElementCopyParameterizedAttributeValue, AXUIElementGetPid, AXValueGetTypeID,
    AXValueGetValue, kAXErrorSuccess, kAXFocusedUIElementAttribute, kAXSecureTextFieldSubrole,
    kAXSelectedTextAttribute, kAXSelectedTextRangeAttribute,
    kAXStringForRangeParameterizedAttribute, kAXSubroleAttribute, kAXValueTypeCFRange,
};
use core_foundation::{
    base::{CFRange, CFType, TCFType},
    string::CFString,
};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;

fn attribute(element: &AXUIElement, name: &'static str) -> Option<CFType> {
    element
        .attribute(&AXAttribute::new(&CFString::from_static_string(name)))
        .ok()
}

fn owner(element: &AXUIElement) -> Option<String> {
    let mut pid = 0;
    // SAFETY: The live element handle is borrowed, and pid is writable.
    let status = unsafe { AXUIElementGetPid(element.as_concrete_TypeRef(), &mut pid) };
    if status != kAXErrorSuccess {
        return None;
    }
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?
            .bundleIdentifier()
            .map(|id| id.to_string())
    })
}

fn selected_range_text(element: &AXUIElement) -> Option<String> {
    let value = attribute(element, kAXSelectedTextRangeAttribute)?;
    let parameter = CFString::from_static_string(kAXStringForRangeParameterizedAttribute);
    let mut range = CFRange::init(0, 0);
    let mut result = std::ptr::null();
    // SAFETY: Check the AXValue type before extracting its range. The value, parameter
    // and element stay alive through the call. A successful Copy returns one owned CFType.
    unsafe {
        if value.type_of() != AXValueGetTypeID()
            || !AXValueGetValue(
                value.as_CFTypeRef().cast_mut().cast(),
                kAXValueTypeCFRange,
                std::ptr::from_mut(&mut range).cast(),
            )
            || range.location < 0
            || range.length <= 0
        {
            return None;
        }
        let status = AXUIElementCopyParameterizedAttributeValue(
            element.as_concrete_TypeRef(),
            parameter.as_concrete_TypeRef(),
            value.as_CFTypeRef(),
            &mut result,
        );
        if status != kAXErrorSuccess || result.is_null() {
            return None;
        }
        CFType::wrap_under_create_rule(result)
            .downcast_into::<CFString>()
            .map(|s| s.to_string())
    }
}

fn focused_control(blocked: &[String]) -> Result<AXUIElement, SelectionError> {
    let excluded = |id: Option<String>| {
        id.is_none_or(|id| blocked.iter().any(|s| s.eq_ignore_ascii_case(&id)))
    };
    if !blocked.is_empty() && excluded(super::frontmost_bundle_id()) {
        return Err(SelectionError::Blocked);
    }
    if !super::accessibility_allowed() {
        return Err(SelectionError::AccessibilityRequired);
    }
    let system = AXUIElement::system_wide();
    let focused = attribute(&system, kAXFocusedUIElementAttribute)
        .and_then(CFType::downcast_into::<AXUIElement>)
        .ok_or(SelectionError::NoSelection)?;
    if !blocked.is_empty() && excluded(owner(&focused)) {
        return Err(SelectionError::Blocked);
    }
    if attribute(&focused, kAXSubroleAttribute)
        .and_then(CFType::downcast_into::<CFString>)
        .is_some_and(|role| role == kAXSecureTextFieldSubrole)
    {
        return Err(SelectionError::SecureField);
    }
    Ok(focused)
}

pub(crate) fn selection(blocked: &[String]) -> Result<String, SelectionError> {
    let focused = focused_control(blocked)?;
    selected(&focused)
}

fn selected(focused: &AXUIElement) -> Result<String, SelectionError> {
    attribute(focused, kAXSelectedTextAttribute)
        .and_then(CFType::downcast_into::<CFString>)
        .map(|value| value.to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| selected_range_text(focused))
        .ok_or(SelectionError::NoSelection)
}

/// Called only by explicit replacement shortcuts. Keep the AX handle on one
/// worker and recheck the editor, selection and range after the model responds.
/// Never synthesize a paste into an unknown or newly focused destination.
pub fn replace_selection(
    blocked: &[String],
    transform: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), SelectionError> {
    let original = focused_control(blocked)?;
    let field = AXAttribute::new(&CFString::from_static_string(kAXSelectedTextAttribute));
    let editable = |e: &AXUIElement| e.is_settable(&field).unwrap_or(false);
    let range = |e: &AXUIElement| {
        attribute(e, kAXSelectedTextRangeAttribute).ok_or(SelectionError::NoSelection)
    };
    if !editable(&original) {
        return Err(SelectionError::ReadOnly);
    }
    let before = range(&original)?;
    let text = selected(&original)?;
    if text.trim().is_empty() {
        return Err(SelectionError::NoSelection);
    }
    let output = transform(&text)?;
    if output.trim().is_empty() {
        return Err(SelectionError::EmptyReplacement);
    }
    let current = focused_control(blocked)?;
    if original != current
        || !editable(&current)
        || text != selected(&current)?
        || before != range(&current)?
    {
        return Err(SelectionError::SelectionChanged);
    }
    current
        .set_attribute(&field, CFString::new(&output).as_CFType())
        .map_err(|e| SelectionError::Other(e.to_string()))
}
