<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Notice } from '#lib/ui/index.ts';

	/** Gefuel runs over plain http:// at a private address (PUBLIC_URL): whoever runs it is told what that means. */
</script>

{#if !window.isSecureContext}<Notice tone="warning">{m.insecure_notice()}</Notice>{/if}
