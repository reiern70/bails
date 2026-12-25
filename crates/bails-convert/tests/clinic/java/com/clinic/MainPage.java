package com.clinic;

import java.time.LocalDate;
import org.apache.wicket.extensions.markup.html.repeater.data.table.DataTable;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.basic.MultiLineLabel;
import org.apache.wicket.model.ResourceModel;
import org.apache.wicket.request.mapper.parameter.PageParameters;

/** The visits of a day. */
@AuthorizeInstantiation("VET")
public class MainPage extends BasePage {
    private LocalDate day;
    private int shown;
    private static final int MOST = 20;
    @SpringBean
    private VisitService visits;

    public MainPage(PageParameters parameters) {
        super(parameters);
        if (parameters.get("day").isNull()) {
            throw new AbortWithHttpErrorCodeException(404);
        }
        shown = parameters.get("shown").toInt(MOST);
        add(new Label("title", new ResourceModel("visits.title")));
        add(new MultiLineLabel("notes", () -> visits.notes(day)).setVisible(false));
        add(new DataTable<Visit, String>("table", columns(), visits.of(day), MOST));
        add(new StaffPanel("staff", MOST));
        add(new Clock("clock"));
    }

    @Override
    public void renderHead(IHeaderResponse response) {
        response.render(CssHeaderItem.forUrl("/visits.css"));
    }
}
