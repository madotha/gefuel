import {
	expect,
	test as base,
	type Browser,
	type BrowserContext,
	type BrowserContextOptions,
	type Page
} from '@playwright/test';
import axe from 'axe-core';

/**
 * Collects what must never happen in a test: a request to another origin, a CSP
 * violation, an error in the console, an uncaught exception. The test fails at
 * the end if anything was collected.
 */
// SvelteKit's route announcer (#svelte-announcer) sets an inline style attribute that the
// CSP (style-src 'self') blocks; the page looks right because app.css repeats the rules.
// Nothing else may violate the CSP. Remove this when the CSP allows the announcer's style
// by hash (style-src-attr with 'unsafe-hashes') or SvelteKit stops using the attribute.
const KNOWN_STYLE_VIOLATION =
	/^(Applying inline style violates the following Content Security Policy|CSP violation: style-src-attr blocked inline)/;
// Firefox names the hash of what it refused: this one is the announcer's style, any other still fails the test.
const KNOWN_IN_FIREFOX =
	/blocked an inline style \(style-src-attr\).*'sha256-S8qMpvofolR8Mpjy4kQvEm7m1q8clzU4dfDH0AmvZjo='/;

// WebKit: a test that opens the next page while SvelteKit still loads a style sheet or a script
// cancels that load, and WebKit reports it as failed, in the console or as an uncaught exception.
// A file that is really missing still counts: as "Failed to load resource".
const CANCELLED_PRELOAD =
	/^(Error: Unable to preload CSS for |TypeError: Importing a module script failed\.)/;

// Firefox reports the same cancelled load as an object without a readable text. It counts as known only as often as
// Firefox really cancelled a load of the app's own files.
const UNREADABLE = 'JSHandle@object';

export class Guard {
	readonly problems: string[] = [];
	private readonly unreadable: string[] = [];
	private cancelledLoads = 0;
	private readonly allowedLoads: RegExp[] = [];
	/** Signed out in the app: what the page had asked for just before is answered with a 401. */
	private leaving = false;
	private readonly allowedOrigins: string[] = [];

	constructor(page: Page, origin: string, browserName: string) {
		page.on('request', (request) => {
			const url = new URL(request.url());
			if (url.pathname === '/api/v1/auth/logout') this.leaving = true;
			else if (request.method() === 'POST' || request.isNavigationRequest()) this.leaving = false;
			// data: and blob: stay inside the page; everything else must be the app itself.
			if (url.protocol === 'data:' || url.protocol === 'blob:' || url.protocol === 'about:') return;
			if (url.origin !== origin && !this.allowedOrigins.includes(url.origin))
				this.problems.push(`request to another origin: ${request.url()}`);
		});
		page.on('requestfailed', (request) => {
			if (browserName !== 'firefox' || request.failure()?.errorText !== 'NS_BINDING_ABORTED')
				return;
			if (new URL(request.url()).pathname.startsWith('/_app/immutable/')) this.cancelledLoads += 1;
		});
		page.on('console', (message) => {
			if (message.type() !== 'error') return;
			const text = message.text();
			if (browserName === 'firefox' && text === UNREADABLE) {
				this.unreadable.push(`console error: ${text} (${message.location().url})`);
				return;
			}
			// Known, see KNOWN_STYLE_VIOLATION below.
			if (KNOWN_STYLE_VIOLATION.test(text)) return;
			if (browserName === 'firefox' && KNOWN_IN_FIREFOX.test(text)) return;
			// WebKit under Playwright: the inspector injects its own inline style sheet, which
			// the CSP refuses.
			// The same violation arrives as event; WebKit reports no source for it. An inline <style>
			// in the app would still be caught by the desktop (Chromium) project.
			if (
				browserName === 'webkit' &&
				/^(Refused to apply a stylesheet|CSP violation: style-src-elem blocked inline)/.test(text)
			)
				return;
			if (browserName === 'webkit' && CANCELLED_PRELOAD.test(text)) return;
			// The browser logs every failed HTTP request as an error, e.g. the 401 of /me while
			// signed out. Only the requests a test names are expected.
			if (/^Failed to load resource/.test(text)) {
				const path = new URL(message.location().url || 'about:blank').pathname;
				if (this.allowedLoads.some((pattern) => pattern.test(path))) return;
				if (this.leaving && / 401 /.test(text) && path.startsWith('/api/v1/')) return;
			}
			this.problems.push(`console error: ${text} (${message.location().url})`);
		});
		page.on('pageerror', (error) => {
			// The same cancelled load, when nothing in the page was waiting for it any more.
			if (browserName === 'webkit' && CANCELLED_PRELOAD.test(error.message)) return;
			this.problems.push(`uncaught exception: ${error.message}`);
		});
		// A CSP violation is also reported as a console error by the browser; the event
		// makes it explicit and gives the directive.
		void page.addInitScript(() => {
			document.addEventListener('securitypolicyviolation', (event) => {
				if (event.sourceFile.startsWith('web-inspector://')) return;
				console.error(
					`CSP violation: ${event.violatedDirective} blocked ${event.blockedURI || 'inline'}`
				);
			});
		});
	}

	/** At the end of a test: everything that was not expected. */
	all(): string[] {
		return [...this.problems, ...this.unreadable.slice(this.cancelledLoads)];
	}

	/** Requests to this origin are expected in this test (e.g. a test identity provider). */
	allowOrigin(origin: string): void {
		this.allowedOrigins.push(origin);
	}

	/** Failed loads (HTTP error statuses) of these paths are expected in this test. */
	allowFailedLoad(...paths: RegExp[]): void {
		this.allowedLoads.push(...paths);
	}
}

/**
 * The glass blur is slow to draw without a graphics chip, and hardly any test looks at it: it is off in the tests,
 * except in these files (`shell` checks the glass itself, `stations` keeps the slow drawing, which can bring out races)
 * and when E2E_REAL_LOOK=on, as in the weekly run.
 */
const KEEPS_BLUR = /[\\/](shell|stations)\.spec\.ts$/;

/**
 * Nothing moves in the tests, the way the app itself does it for people who ask for less motion: axe never measures in the
 * middle of a fade. Only `motion` looks at the movements.
 */
const stillness = (): BrowserContextOptions =>
	/[\\/]motion\.spec\.ts$/.test(test.info().file) ? {} : { reducedMotion: 'reduce' };

async function withoutBlur(context: BrowserContext): Promise<void> {
	if (process.env.E2E_REAL_LOOK === 'on' || KEEPS_BLUR.test(test.info().file)) return;
	// A style sheet made by a script: the CSP (style-src 'self') stays as it is and allows it.
	await context.addInitScript(() => {
		const sheet = new CSSStyleSheet();
		sheet.replaceSync(
			'*, ::backdrop { -webkit-backdrop-filter: none !important; backdrop-filter: none !important; }'
		);
		document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
	});
}

/**
 * A slow day, for finding tests that depend on the moment: E2E_SLOW=<number> holds back every request of the app and every
 * answer by up to 0.4 s, each by another time, and gives Chromium a quarter of the processor. The same number gives the same
 * times. What is right must also be right then; only the limits for a whole test are longer (playwright.config.ts).
 */
async function slowly(context: BrowserContext, browserName: string): Promise<void> {
	const seed = Number(process.env.E2E_SLOW);
	if (!seed) return;
	await context.addInitScript((start) => {
		// Taken before a test can put its own clock in their place.
		const [send, later] = [window.fetch.bind(window), window.setTimeout.bind(window)];
		let state = (start * 7919 + location.pathname.length * 104729) >>> 0;
		const pause = () => {
			state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
			return new Promise((done) => later(done, (state / 2 ** 32) * 400));
		};
		window.fetch = async (what, how) => {
			const signal = how?.signal ?? (what instanceof Request ? what.signal : undefined);
			await pause();
			const answer = await send(what, how);
			await pause();
			signal?.throwIfAborted();
			return answer;
		};
	}, seed);
	if (browserName !== 'chromium') return;
	context.on('page', (page) => {
		void context
			.newCDPSession(page)
			.then((session) => session.send('Emulation.setCPUThrottlingRate', { rate: 4 }))
			// Closed already.
			.catch(() => undefined);
	});
}

/**
 * Chromium sometimes answers `navigator.languages` with its own English although the test's language was set and is sent with every request:
 * a page then came up in English, about once in 150 loads. The app reads it once, at the start.
 */
async function speaks(
	context: BrowserContext,
	browserName: string,
	locale: string | undefined
): Promise<void> {
	if (browserName !== 'chromium' || locale === undefined) return;
	await context.addInitScript((language) => {
		const languages = Object.freeze([language]);
		Object.defineProperty(Navigator.prototype, 'language', { get: () => language });
		Object.defineProperty(Navigator.prototype, 'languages', { get: () => languages });
	}, locale);
}

/** Another device: a context like the test's own. Use this instead of browser.newContext(). */
export async function newDevice(browser: Browser): Promise<BrowserContext> {
	const context = await browser.newContext({ ...test.info().project.use, ...stillness() });
	await withoutBlur(context);
	await speaks(context, browser.browserType().name(), test.info().project.use.locale);
	await slowly(context, browser.browserType().name());
	return context;
}

export const test = base.extend<{ guard: Guard }>({
	contextOptions: async ({ contextOptions }, use) => {
		await use({ ...contextOptions, ...stillness() });
	},
	context: async ({ context, browserName, locale }, use) => {
		await withoutBlur(context);
		await speaks(context, browserName, locale);
		await slowly(context, browserName);
		await use(context);
	},
	guard: [
		async ({ page, baseURL, browserName }, use) => {
			const guard = new Guard(page, new URL(baseURL ?? 'http://localhost').origin, browserName);
			// The signed-out start of every page asks /me and gets a 401 (or 403 while the
			// password must change): that is the protocol, not an error.
			guard.allowFailedLoad(/^\/api\/v1\/me$/);
			await use(guard);
			expect(guard.all(), 'requests, CSP violations and console errors').toEqual([]);
		},
		{ auto: true }
	]
});

export { expect };

/** From 1100 px the app has the sidebar, "More" beside its sections, and sheets at the right edge. */
export const isDesktop = (page: Page): boolean => (page.viewportSize()?.width ?? 0) >= 1100;

/**
 * For a test about the phone layout that also runs in the desktop's browser: the widest window that still has it. The same
 * things on the desktop: tests/desktop.spec.ts.
 */
export async function phoneLayout(page: Page): Promise<void> {
	if (isDesktop(page)) await page.setViewportSize({ width: 1099, height: 800 });
}

const TAP_MINIMUM = 44;
/**
 * An edge to drag (only on the desktop) is narrower, or it would lie over the links beside it: the least of WCAG 2.2 AA (2.5.8). The
 * keys do the same, and the sidebar has a button of full size, too.
 */
const EDGE_WIDTH = 24;

/** Every visible interactive element must be at least 44 x 44 px (rounding tolerance 0.5). */
export async function expectTapTargets(page: Page): Promise<void> {
	const small = await page.evaluate(
		([minimum, edge]) => {
			const selector = [
				'a[href]',
				'button',
				'input:not([type=hidden])',
				'select',
				'textarea',
				'summary',
				'[role=button]',
				'[role=link]',
				'[role=tab]',
				'[role=switch]',
				'[tabindex]:not([tabindex="-1"])'
			].join(',');
			const found: string[] = [];
			for (const element of new Set(document.querySelectorAll(selector))) {
				if (element.closest('[aria-hidden="true"], [hidden], [inert]')) continue;
				// A radio button or checkbox is operated through its label.
				const target =
					element instanceof HTMLInputElement && ['radio', 'checkbox'].includes(element.type)
						? (element.closest('label') ?? element)
						: element;
				const style = getComputedStyle(target);
				if (style.display === 'none' || style.visibility === 'hidden') continue;
				const box = target.getBoundingClientRect();
				if (box.width === 0 && box.height === 0) continue;
				const wide = edge > 0 && element.getAttribute('role') === 'separator' ? edge : minimum;
				if (box.width < wide - 0.5 || box.height < minimum - 0.5) {
					const label =
						(element.getAttribute('aria-label') ?? element.textContent ?? '').trim().slice(0, 30) ||
						element.getAttribute('name') ||
						element.tagName;
					found.push(
						`${element.tagName.toLowerCase()} "${label}": ${box.width.toFixed(1)} x ${box.height.toFixed(1)}`
					);
				}
			}
			return found;
		},
		[TAP_MINIMUM, isDesktop(page) ? EDGE_WIDTH : 0] as const
	);
	expect(small, `interactive elements smaller than ${TAP_MINIMUM} x ${TAP_MINIMUM} px`).toEqual([]);
}

const animationsDone = (page: Page) =>
	page.evaluate(() =>
		Promise.allSettled(document.getAnimations().map((animation) => animation.finished))
	);

const AXE_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'];

/** The findings on the page as it is now; null when axe is not in it yet. */
const axeFindings = (page: Page) =>
	page.evaluate(async (tags) => {
		const inPage = (window as unknown as { axe?: typeof axe }).axe;
		if (!inPage) return null;
		const { violations } = await inPage.run(document, {
			runOnly: { type: 'tag', values: tags },
			resultTypes: ['violations']
		});
		return violations
			.filter(({ impact }) => impact === 'serious' || impact === 'critical')
			.map(({ id, impact, help, nodes }) => ({
				rule: id,
				impact,
				help,
				targets: nodes.map((node) => node.target.join(' '))
			}));
	}, AXE_TAGS);

/**
 * axe on the current page: no serious or critical findings. It runs in the page itself and is loaded once per document;
 * the ready-made AxeBuilder opens a second page for every scan, which took longer than the scan.
 */
export async function expectAccessible(page: Page): Promise<void> {
	// While something fades in, its colours are not the ones people read: wait until it stands.
	// An animation that never ends would be a reason to look, so it runs into the test's timeout.
	await animationsDone(page);
	// The app has no frames. One that comes would need axe as well.
	expect(page.frames(), 'frames that axe would not look into').toHaveLength(1);
	let found = await axeFindings(page);
	if (found === null) {
		await page.evaluate(axe.source);
		found = await axeFindings(page);
	}
	expect(found, `axe findings on ${page.url()}`).toEqual([]);
}

/** Nothing is wider than the window. */
export async function expectNoOverflow(page: Page, what: string): Promise<void> {
	// Right after the window became narrower the sidebar is still about to go.
	if (!isDesktop(page)) await expect(page.locator('nav .places')).toHaveCount(0);
	// A sheet slides in, sometimes only a moment after the window has changed: until it stands, it lies partly outside. What
	// stays outside fails.
	const wide = () =>
		page.evaluate(() => {
			const width = document.documentElement.clientWidth;
			const found = [...document.querySelectorAll('body *')]
				.filter((element) => {
					if (element.closest('.visually-hidden, #svelte-announcer, svg')) return false;
					const box = element.getBoundingClientRect();
					return box.width > 0 && (box.right > width + 1 || box.left < -1);
				})
				.map((element) => `${element.tagName} ${element.textContent?.trim().slice(0, 30)}`);
			return { found, scroll: document.documentElement.scrollWidth - width };
		});
	await animationsDone(page);
	await expect.poll(wide, { message: what }).toEqual({ found: [], scroll: 0 });
}

/** The checks every visited page goes through. */
export async function checkPage(page: Page): Promise<void> {
	await expectAccessible(page);
	await expectTapTargets(page);
}

/** The initial admin password: read from the log by ./dev e2e and handed over. */
export function initialPassword(): string {
	const password = process.env.E2E_ADMIN_PASSWORD;
	if (!password) throw new Error('E2E_ADMIN_PASSWORD is not set (./dev e2e sets it)');
	return password;
}
