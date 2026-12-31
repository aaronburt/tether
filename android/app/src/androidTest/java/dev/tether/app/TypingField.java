package dev.tether.app;

import android.app.Activity;
import android.os.Bundle;
import android.text.InputType;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

public class TypingField extends Activity {
    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(40, 100, 40, 40);

        TextView outcome = new TextView(this);
        outcome.setContentDescription("outcome");
        outcome.setText("waiting");

        EditText note = field("note", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        EditText search = field("search", InputType.TYPE_CLASS_TEXT);
        search.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        search.setOnEditorActionListener((view, action, event) -> {
            outcome.setText("searched " + view.getText());
            return true;
        });
        EditText password =
            field("password", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        password.setImeOptions(EditorInfo.IME_ACTION_DONE);
        password.setOnEditorActionListener((view, action, event) -> {
            outcome.setText("unlocked " + view.getText());
            return true;
        });

        page.addView(outcome);
        page.addView(note);
        page.addView(search);
        page.addView(password);
        setContentView(page);
    }

    private EditText field(String name, int type) {
        EditText field = new EditText(this);
        field.setContentDescription(name);
        field.setInputType(type);
        return field;
    }
}
