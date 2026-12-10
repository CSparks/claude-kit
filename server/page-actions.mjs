// page-actions — expression builders for browser-dom `actions`; each returns a string the page evaluates.
//
//   click(selector)                    click the first match
//   clickText(selector, text)          click the first match whose text is exactly `text`
//   typeInto(selector, text)           set an input's value through the native setter and fire `input`
//   dragTo(sourceSelector, targetSelector)   dragstart, dragenter, dragover, drop, dragend on one shared DataTransfer
//   waitForText(text, ms = 8000)       promise: true once the body text includes `text`, false after `ms`

const q = JSON.stringify;

export const click = (selector) => `document.querySelector(${q(selector)}).click()`;

export const clickText = (selector, text) => `[...document.querySelectorAll(${q(selector)})].find((e) => e.textContent.trim() === ${q(text)}).click()`;

export const typeInto = (selector, text) => `(() => {
  const input = document.querySelector(${q(selector)});
  const proto = input instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(input, ${q(text)});
  input.dispatchEvent(new Event('input', { bubbles: true }));
})()`;

export const dragTo = (sourceSelector, targetSelector) => `(() => {
  const source = document.querySelector(${q(sourceSelector)});
  const target = document.querySelector(${q(targetSelector)});
  const dataTransfer = new DataTransfer();
  const fire = (el, type) => el.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }));
  fire(source, 'dragstart');
  fire(target, 'dragenter');
  fire(target, 'dragover');
  fire(target, 'drop');
  fire(source, 'dragend');
})()`;

export const waitForText = (text, ms = 8000) => `new Promise((resolve) => {
  const end = Date.now() + ${ms};
  const check = () => {
    if (document.body.innerText.includes(${q(text)})) resolve(true);
    else if (Date.now() >= end) resolve(false);
    else setTimeout(check, 50);
  };
  check();
})`;
