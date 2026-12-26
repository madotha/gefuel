<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
</script>

<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
<a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer">
	{m.map_credit()}<span class="visually-hidden">, {m.map_credit_hint()}</span>
</a>

<style>
	a {
		display: inline-flex;
		align-items: center;
		min-height: var(--tap);
		color: var(--text-secondary);
	}
</style>
