/**
 * Element picker injection script for sandboxed iframes.
 *
 * Appended to the iframe srcdoc when the element picker is active.
 * Handles mousemove → highlight + click → select inside the iframe,
 * communicating back to the parent via postMessage with "helios:" prefix.
 *
 * Security: Only listens for "helios:picker-enable" / "helios:picker-disable"
 * from parent. Only posts "helios:element-hover" / "helios:element-selected"
 * back to parent. No eval, no DOM mutation beyond cursor + outline styling.
 *
 * @module
 */

/**
 * Inline script injected at the end of iframe srcdoc `<body>`.
 *
 * Uses `parent.postMessage(..., '*')` because the iframe uses srcdoc
 * (origin "null") — targetOrigin matching is not possible. Source validation
 * happens on the parent side (T-08-15, T-08-18).
 */
export const HELIOS_PICKER_SCRIPT = `
<script data-helios-picker>
(function() {
  var pickerActive = false;
  var lastHighlighted = null;

  window.addEventListener('message', function(e) {
    if (e.data && e.data.type === 'helios:picker-enable') {
      pickerActive = true;
      document.body.style.cursor = 'crosshair';
    }
    if (e.data && e.data.type === 'helios:picker-disable') {
      pickerActive = false;
      document.body.style.cursor = '';
      if (lastHighlighted) {
        lastHighlighted.style.outline = '';
        lastHighlighted = null;
      }
    }
  });

  document.addEventListener('mousemove', function(e) {
    if (!pickerActive) return;
    if (lastHighlighted) lastHighlighted.style.outline = '';
    var el = document.elementFromPoint(e.clientX, e.clientY);
    if (el && el !== document.body && el !== document.documentElement) {
      lastHighlighted = el;
      var rect = el.getBoundingClientRect();
      var id = el.id || (el.tagName.toLowerCase() + '_' + Array.from(el.parentNode.children).indexOf(el));
      parent.postMessage({
        type: 'helios:element-hover',
        elementId: id,
        boundingRect: { top: rect.top, left: rect.left, width: rect.width, height: rect.height }
      }, '*');
    }
  });

  document.addEventListener('click', function(e) {
    if (!pickerActive) return;
    e.preventDefault();
    e.stopPropagation();
    var el = e.target;
    var id = el.id || (el.tagName.toLowerCase() + '_' + Array.from(el.parentNode.children).indexOf(el));
    parent.postMessage({ type: 'helios:element-selected', elementId: id }, '*');
    pickerActive = false;
    document.body.style.cursor = '';
    if (lastHighlighted) {
      lastHighlighted.style.outline = '';
      lastHighlighted = null;
    }
  }, true);
})();
</script>`;
