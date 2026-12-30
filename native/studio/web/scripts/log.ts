export type LogLevel = "INFO" | "WARNING" | "ERROR" | "DEBUG";

/** Callers supply fixed operational messages, never URLs, tokens or provider payloads. */
export function log(level: LogLevel, message: string): void {
  if (level === "DEBUG" && process.env.NUMERA_DEBUG !== "1") return;
  const stream = level === "ERROR" ? process.stderr : process.stdout;
  stream.write(`${new Date().toISOString()} ${level} ${message}\n`);
}
