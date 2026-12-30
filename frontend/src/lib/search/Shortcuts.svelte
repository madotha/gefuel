<script lang="ts">
	import type { Me } from '#lib/api/client.ts';
	import KeysSheet from './KeysSheet.svelte';
	import { saveForm, shortcutOf } from './keys.ts';
	import { apple, search, shortcuts } from './search.svelte.ts';
	import SearchDialog from './SearchDialog.svelte';

	/** The app's two shortcuts, and what they open. Once in the root layout, for whoever is signed in. */
	let { me, sso }: { me: Me; sso: boolean } = $props();

	function pressed(event: KeyboardEvent) {
		if (!shortcuts.on || event.isComposing) return;
		const shortcut = shortcutOf(event, apple);
		if (shortcut === null) return;
		if (shortcut === 'search') {
			// A question or a sheet over the page comes first.
			if (!search.open && document.querySelector('dialog[open]:not(.beside)')) return;
			if (!event.repeat) search.open = !search.open;
		} else if (event.repeat || !saveForm(event.target)) return;
		event.preventDefault();
		// The form has its own use for Enter.
		event.stopPropagation();
	}
</script>

<svelte:window onkeydowncapture={pressed} />

<SearchDialog {me} {sso} />
<KeysSheet />
