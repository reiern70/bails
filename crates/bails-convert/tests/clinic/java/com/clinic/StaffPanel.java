package com.clinic;

@AuthorizeAction(action = Action.RENDER, roles = "BOSS")
public class StaffPanel extends Panel {
    public StaffPanel(String id) {
        super(id);
        add(new Label("count", Model.of(3)));
    }
}
