export function redactSecret(value, secret) {
  const text = String(value ?? "");
  if (typeof secret !== "string" || secret.length === 0) return text;
  return text.split(secret).join("[REDACTED]");
}
