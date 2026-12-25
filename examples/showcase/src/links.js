// Tells the server that the popup window the page opened was closed.

window.Bails?.Event.subscribe("/links/window-closed", () => {
	const closings = document.getElementById("links-closings");
	if (closings) {
		window.Bails.fire(closings, "window-closed");
	}
});
