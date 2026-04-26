/**
 * SkipToContent — keyboard navigation skip link.
 *
 * Renders as the first focusable element in the DOM so keyboard users can
 * bypass repetitive navigation content and jump straight to the main content area.
 *
 * Visually hidden by default (positioned off-screen). Becomes visible on
 * :focus-visible, appearing in the top-left corner with the accent focus style.
 *
 * Links to `#main-content` which maps to the `role="main"` element in Shell.
 *
 * SET-08 compliance: first focusable element in tab order, visible on focus.
 *
 * @module
 */

/**
 * Visually hidden skip link that becomes visible on keyboard focus.
 * Must be the first child element rendered in Shell, before TitleBar.
 */
export function SkipToContent() {
  return (
    <a href="#main-content" className="skip-to-content">
      Skip to main content
    </a>
  );
}
