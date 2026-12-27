<script lang="ts">
	import { amount, pullToRefresh, time } from '#lib/motion/index.ts';
	import Icon from './Icon.svelte';

	/**
	 * Pulling the page down loads it again, in an installed app: a round mark comes down with the finger, is full where letting go refreshes, and
	 * turns until everything is there.
	 */
	interface Props {
		/** Asked at the first touch: nothing is open that would be in the way. */
		enabled: (under: Element) => boolean;
		/** Loads the page again; resolves when that is done. */
		refresh: () => Promise<void>;
		/** What a screen reader hears meanwhile. */
		busyLabel: string;
	}

	let { enabled, refresh, busyLabel }: Props = $props();

	/** Null: nothing is pulled. */
	let share = $state<number | null>(null);
	let busy = $state(false);

	async function run() {
		busy = true;
		// Long enough to be seen, also when everything is there at once.
		const seen = new Promise((done) => setTimeout(done, time('refresh-least')));
		try {
			await Promise.all([refresh(), seen]);
		} finally {
			busy = false;
		}
	}

	$effect(() =>
		pullToRefresh({
			enabled: (under) => !busy && enabled(under),
			far: () => amount('refresh-far'),
			move: (now) => (share = now),
			release: (go) => {
				share = null;
				if (go) void run();
			}
		})
	);
</script>

<div
	class={['pull', { held: share !== null, busy, full: busy || (share ?? 0) >= 1 }]}
	style:--share={busy ? 1 : Math.min(share ?? 0, 1.3)}
	data-pull-refresh={busy ? 'busy' : share === null ? 'rest' : share >= 1 ? 'full' : 'pulled'}
	aria-hidden="true"
>
	<span><Icon name="again" size={22} weight={2.2} /></span>
</div>
<div class="visually-hidden" role="status">{busy ? busyLabel : ''}</div>

<style>
	.pull {
		position: fixed;
		z-index: 11; /* over the bar at the top, under the sheets */
		top: env(safe-area-inset-top, 0px);
		left: 50%;
		display: grid;
		place-items: center;
		width: 2.5rem;
		height: 2.5rem;
		margin-left: -1.25rem;
		border-radius: 50%;
		background: var(--surface);
		box-shadow: var(--shadow-card);
		color: var(--text-secondary);
		opacity: min(1, var(--share) * 1.6);
		transform: translateY(calc(-3rem + var(--share) * 4rem));
		transition:
			transform var(--motion-in-time) var(--motion-in-curve),
			opacity var(--motion-in-time) var(--motion-in-curve);
		pointer-events: none;
	}
	.pull:not(.held, .busy) {
		visibility: hidden;
		transition:
			transform var(--motion-out-time) var(--motion-out-curve),
			opacity var(--motion-out-time) var(--motion-out-curve),
			visibility 0s var(--motion-out-time);
	}
	/* Under the finger, not behind it. */
	.held {
		transition: none;
	}
	.full {
		color: var(--accent-text);
	}
	span {
		display: grid;
		transform: rotate(calc(var(--share) * 270deg));
	}
	.busy span {
		animation: turn 0.9s linear infinite;
	}
	@keyframes turn {
		from {
			transform: rotate(270deg);
		}
		to {
			transform: rotate(630deg);
		}
	}
</style>
