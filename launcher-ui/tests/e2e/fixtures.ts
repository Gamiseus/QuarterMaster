import { test as base } from "@playwright/test";

export * from "@playwright/test";

// After many quick connections Windows can refuse a new socket for a moment
// (net::ERR_NO_BUFFER_SPACE, net::ERR_ADDRESS_IN_USE). A page load that fails that way is tried
// again, twice at most; any other failure fails the test as before.
const TRANSIENT = /net::ERR_(NO_BUFFER_SPACE|ADDRESS_IN_USE)/;

export const test = base.extend({
  page: async ({ page }, use) => {
    const goto = page.goto.bind(page);
    page.goto = async (url, options) => {
      for (let attempt = 1; ; attempt++) {
        try {
          return await goto(url, options);
        } catch (e) {
          if (attempt >= 3 || !TRANSIENT.test(String(e))) throw e;
          await new Promise((r) => setTimeout(r, 500 * attempt));
        }
      }
    };
    await use(page);
  },
});
