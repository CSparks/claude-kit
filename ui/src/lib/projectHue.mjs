// Stable per-project colour: a hue in 0..359 folded from the project key's char codes.

export function projectHue(key) {
  let h = 0;
  for (let i = 0; i < key.length; i++) h = (h * 31 + key.charCodeAt(i)) % 360;
  return h;
}

export function projectColor(key) {
  return `hsl(${projectHue(key)} 62% 52%)`;
}
