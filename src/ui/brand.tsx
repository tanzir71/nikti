import { PRODUCT_NAME } from '@/brand';

export function BrandMark() {
  return (
    <span aria-hidden="true" className="brand-symbol">
      <i />
      <i />
      <i />
    </span>
  );
}

export function BrandWordmark() {
  return (
    <span className="brand-wordmark">
      <BrandMark />
      {PRODUCT_NAME}
    </span>
  );
}
