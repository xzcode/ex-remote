// A device code is a connection hint, never an authentication credential.
// Only presentation separators are normalized; invalid characters remain
// visible so a mistyped or pasted value cannot select a different device.
export function normalizeDeviceCode(value: string): string {
  return value.replace(/[\s-]/g, "").toLowerCase();
}

export function validDeviceCode(value: string): boolean {
  return /^[a-f0-9]{20}$/.test(normalizeDeviceCode(value));
}

export function formatDeviceCode(value: string): string {
  const code = normalizeDeviceCode(value);
  return validDeviceCode(code) ? code.match(/.{4}/g)!.join("-") : value;
}
