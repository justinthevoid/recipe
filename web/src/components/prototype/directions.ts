// Keep a single converter and toggle independent treatments around H.
export const labels = {
  A: 'Neutral workbench', B: 'Photographic catalogue', C: 'Contact sheet',
  H: 'Hybrid', H1: 'Typography', H2: 'Ink controls', H3: 'Photo first', H4: 'Combined'
} as const;

export type Variant = keyof typeof labels;
export const withType = (v: Variant) => v === 'H1' || v === 'H4';
export const withInk = (v: Variant) => v === 'H2' || v === 'H4';
export const withPhoto = (v: Variant) => v === 'H3' || v === 'H4';
