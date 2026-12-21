<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Computed {
		label: string;
		value: string;
		unit?: string;
	}

	interface Props {
		/** The value calculated from what was typed. */
		main: Computed;
		/** A second one at the end of the line. */
		side?: Computed;
		/** The save button: `light`, `large`. */
		children: Snippet;
	}

	let { main, side, children }: Props = $props();
</script>

<!-- Stays at the bottom of the window. The footer is sticky and comes last in the form, so it
     never covers the end of the page. -->
<div class="glass glass-footer footer">
	<div class="inner">
		<div class="values" role="status">
			<div>
				<span class="label">{main.label}</span>
				<span class="number total">
					{main.value}
					{#if main.unit}<span class="unit">{main.unit}</span>{/if}
				</span>
			</div>
			{#if side}
				<div class="side">
					<span class="label">{side.label}</span>
					<span class="number second">
						{side.value}
						{#if side.unit}<span class="unit">{side.unit}</span>{/if}
					</span>
				</div>
			{/if}
		</div>
		{@render children()}
	</div>
</div>

<style>
	.footer {
		--focus: var(--on-hero);
		position: sticky;
		bottom: 0;
		z-index: 5;
		/* Out of the page's side padding, to the window's edges on a phone. */
		margin: var(--space-5) calc(-1 * max(var(--space-4), var(--safe-right)))
			calc(-1 * (var(--space-6) + max(var(--nav-bottom), var(--safe-bottom))))
			calc(-1 * max(var(--space-4), var(--safe-left)));
		padding: var(--space-4) max(1.25rem, var(--safe-right)) max(var(--space-4), var(--safe-bottom))
			max(1.25rem, var(--safe-left));
		border-top: 1px solid var(--edge-footer);
		border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
		color: var(--on-hero);
		box-shadow: var(--shadow-footer);
	}
	.inner {
		display: flex;
		flex-direction: column;
		gap: 0.875rem;
	}
	.values {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 0 var(--space-4);
	}
	.values > div {
		display: flex;
		flex-direction: column;
	}
	.side {
		margin-inline-start: auto;
		text-align: end;
	}
	.label {
		font-size: var(--text-footnote);
		font-weight: 700;
		color: var(--on-hero-secondary);
	}
	.total {
		font-size: var(--number-total);
		line-height: 1.1;
	}
	.second {
		font-size: var(--text-title);
		line-height: 1.3;
	}
	.unit {
		font-family: var(--font);
		font-size: var(--text-callout);
		font-weight: 700;
		letter-spacing: 0;
		color: var(--on-hero-secondary);
	}
</style>
