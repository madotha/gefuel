<script lang="ts">
	import type { ToastMessage } from '#lib/toast.svelte.ts';
	import { comeIn, goOut } from '#lib/motion/index.ts';
	import Icon from './Icon.svelte';

	interface Props {
		message: ToastMessage | null;
		closeLabel: string;
		/** Closed by the user or after its time; not called for a message that was replaced. */
		onclose: (message: ToastMessage) => void;
	}

	let { message, closeLabel, onclose }: Props = $props();

	let box = $state<HTMLElement>();
	const there = $derived(message !== null);
	// Before it is taken out of the page.
	$effect.pre(() => {
		if (!there && box) goOut(box, 'toast');
	});
	$effect(() => {
		if (there && box) comeIn(box, 'toast');
	});

	let hovered = $state(false);
	let focused = $state(false);
	/** What is left of the shown message's time. */
	let left = { message: null as ToastMessage | null, ms: 0 };

	$effect(() => {
		const shown = message;
		if (shown === null) {
			hovered = false;
			focused = false;
			return;
		}
		if (left.message !== shown) left = { message: shown, ms: shown.ms ?? 6000 };
		if (hovered || focused || left.ms === Infinity) return;
		const since = performance.now();
		const timer = setTimeout(() => onclose(shown), left.ms);
		return () => {
			clearTimeout(timer);
			left.ms = Math.max(1000, left.ms - (performance.now() - since));
		};
	});

	function act() {
		const shown = message;
		if (!shown) return;
		onclose(shown);
		void shown.action?.run();
	}
</script>

<!-- The live region is always there: a screen reader announces only what changes inside it. -->
<div role="status">
	{#if message}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			bind:this={box}
			class="toast"
			onpointerenter={(event) => (hovered = event.pointerType === 'mouse')}
			onpointerleave={() => (hovered = false)}
			onfocusin={() => (focused = true)}
			onfocusout={(event) =>
				(focused = event.currentTarget.contains(event.relatedTarget as Node | null))}
		>
			<p>{message.text}</p>
			<div class="buttons">
				{#if message.action}
					<button type="button" class="action give" onclick={act}>
						{message.action.label}
					</button>
				{/if}
				<button
					type="button"
					class="close give"
					aria-label={closeLabel}
					onclick={() => message && onclose(message)}
				>
					<Icon name="close" size={18} weight={2.6} />
				</button>
			</div>
		</div>
	{/if}
</div>

<style>
	.toast {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 0 var(--space-2);
		padding: var(--space-2) var(--space-2) var(--space-2) var(--space-4);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--text);
		box-shadow: var(--shadow-sheet);
	}
	p {
		flex: 1 1 10rem;
		min-width: 0;
		padding-block: var(--space-1);
		font-size: var(--text-callout);
		overflow-wrap: anywhere;
	}
	.buttons {
		display: flex;
		align-items: center;
	}
	button {
		display: flex;
		align-items: center;
		justify-content: center;
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 0;
		border-radius: var(--radius-pill);
		background: transparent;
		color: var(--accent-text);
		font-weight: 700;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.close {
		padding: 0;
		color: var(--text-secondary);
	}
</style>
