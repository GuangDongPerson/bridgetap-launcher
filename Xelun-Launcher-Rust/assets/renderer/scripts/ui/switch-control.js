/**
 * The only switch factory used by launcher UI.
 *
 * <p>Keeping state in `aria-checked` lets the shared `.switch` / `.switch__knob` CSS own both the
 * track colour and knob translation. Every caller therefore gets the same transition, including
 * dynamic plugin settings whose field type is `switch`.
 */

function el(tag, className) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  return node;
}

export function setSwitchState(button, on) {
  button.setAttribute('aria-checked', on ? 'true' : 'false');
}

export function createSwitchControl(value, onChange, options = {}) {
  const button = el('button', 'switch' + (options.className ? ' ' + options.className : ''));
  button.type = 'button';
  button.setAttribute('role', 'switch');
  const on = value === true || value === 'true';
  setSwitchState(button, on);
  button.append(el('span', 'switch__knob'));
  button.addEventListener('click', (event) => {
    if (options.stopPropagation) {
      event.stopPropagation();
    }
    const next = button.getAttribute('aria-checked') !== 'true';
    setSwitchState(button, next);
    onChange(next);
  });
  return button;
}
