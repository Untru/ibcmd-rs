Function Caption()
    QueryText = "SELECT
    #Delete
    |   OldName
    #EndDelete
    #Insert
    |   NewName
    #EndInsert
    |FROM Example";
    Return NStr("en = 'Order %1'");
EndFunction
