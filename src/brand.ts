export const PRODUCT_NAME = 'Nikti';
export const PRODUCT_ID = 'nikti';
export const UI_STORAGE_KEY = `${PRODUCT_ID}-ui-v1`;

export function appEvent(name: string) {
  return `${PRODUCT_ID}-${name}`;
}
