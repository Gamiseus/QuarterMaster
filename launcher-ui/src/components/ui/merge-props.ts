type Props = Record<PropertyKey, unknown>;

/** Merges spread props left to right: functions under the same key all run in order (an event handler
 * that calls preventDefault stops the later ones), other values from later objects win. Symbol keys
 * (bits-ui attachments) are kept. */
export function mergeProps(...sources: Props[]): Props {
  const merged: Props = {};
  for (const source of sources) {
    for (const key of Reflect.ownKeys(source)) {
      const a = merged[key];
      const b = source[key];
      if (typeof a === "function" && typeof b === "function") {
        merged[key] = function (this: unknown, ...args: unknown[]) {
          a.apply(this, args);
          if (!(args[0] instanceof Event && args[0].defaultPrevented)) b.apply(this, args);
        };
      } else if (b !== undefined) {
        merged[key] = b;
      }
    }
  }
  return merged;
}
