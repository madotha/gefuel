<script lang="ts">
	import type { HTMLButtonAttributes } from 'svelte/elements';

	interface Props extends Omit<HTMLButtonAttributes, 'children'> {
		/** Accessible name and visible text, e.g. "New fuel stop". */
		label: string;
	}

	let { label, type = 'button', ...rest }: Props = $props();
</script>

<!-- Bottom action, thumb-reachable; the full tab bar comes with the navigation. Navigation to /add is wired up with the routes. -->
<nav>
	<button {type} {...rest}>
		<svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" focusable="false">
			<path d="M8 2v12M2 8h12" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
		</svg>
		{label}
	</button>
</nav>

<style>
	nav {
		position: fixed;
		inset: auto 0 0 0;
		display: flex;
		justify-content: center;
		padding: var(--space-3) var(--space-4) calc(var(--space-3) + var(--safe-bottom));
		background: var(--bar-bg);
		backdrop-filter: blur(20px);
		border-top: 0.5px solid var(--separator);
	}
	button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: var(--space-2);
		width: 100%;
		max-width: var(--content-max);
		min-height: 3rem;
		border-radius: var(--radius);
		background: var(--accent);
		color: var(--on-accent);
		font-weight: 600;
		border: 0;
		font-size: var(--text-body);
		cursor: pointer;
	}
	button:active {
		opacity: 0.7;
	}
</style>
